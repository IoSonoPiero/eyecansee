//! Reading and decoding in the background: the UI asks, the loader answers through a channel.
//! Images for the viewer start straight away; thumbnails go through a priority queue that the
//! UI rewrites when the selection or the visible rows change.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

use eframe::egui::Context;
use tokio::runtime::Handle;
use tokio::sync::{Notify, Semaphore};

use crate::source::{self, File, Store};
use crate::thumb_queue::{ThumbQueue, maintain, thumb_worker};
use crate::{decode, thumbcache, transfer};
use crate::video_read::{slow_video, video_input_copied, video_still, SLOW};

mod cad_stop;
mod delete;
mod delete_together;
mod delete_told;
mod meta;
mod pixels;
mod msg;
mod original;
#[cfg(feature = "pdf")]
mod pdf_load;
mod siblings;
mod trash_folders;
mod turn;

#[cfg(feature = "pdf")]
pub(crate) use pdf_load::thumbnail as pdf_thumbnail;
#[cfg(feature = "pdf")]
pub(crate) use pdf_load::on_disk as pdf_on_disk;
#[cfg(all(test, feature = "pdf"))]
pub(crate) use pdf_load::LAYERS_ASKED;

pub(crate) use msg::replaced;
pub(crate) use siblings::{siblings, siblings_told};
pub use msg::{Msg, PasteTaken};
pub use turn::Made;

/// Error id of an image left out of "Save": animated, several pages, a Motion Photo (`save_back::can_turn_in_place`).
pub const SKIPPED: &str = "save-skipped";

/// Side of the decoded thumbnails; the grid shows them at this size or smaller.
pub const THUMB_SIDE: u32 = 256;

/// How long the details under the thumbnails wait for the cache's writer (`load_infos`): a
/// writer held longer (a slow disk, a VACUUM) does not hold them, they are read as they are.
pub(crate) const WRITTEN_WITHIN: std::time::Duration = std::time::Duration::from_secs(3);

/// A source error sent as the `String` of `Msg::Loaded` or `Msg::Meta`, with its Fluent id
/// ("id\u{1}detail"): `on_loaded` and `on_meta` translate it. Of `Msg::Loaded`, only the viewer's
/// `load_full` sends it; a busy phone showed the raw "device busy" (Windows Photos importing,
/// 2026-11-08).
fn with_id((id, detail): crate::source::Error) -> String {
    format!("{id}\u{1}{detail}")
}

/// The generations of every loader of the process: those of a new source never are those of the
/// one before, whose late results were taken by position for the folder open (audit 1.2), and
/// its requests still waiting stop at once (`load_full`).
static GENERATION: std::sync::LazyLock<Arc<AtomicU64>> = std::sync::LazyLock::new(Arc::default);

/// How many pictures are read together for the viewer (`Loader::load_full`).
const FULL_AT_ONCE: usize = 2;

#[cfg(test)]
thread_local! {
    /// The folders whose reading started from this thread (`Loader::list`), answered or not: the
    /// answer of a quick disk may be taken in within the frame that asked for it.
    pub(crate) static LISTED: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
    /// The calls of `Loader::load_infos` on this thread.
    pub(crate) static INFOS_ASKED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub struct Loader {
    rt: Handle,
    op: Store,
    base: String,
    tx: Sender<Msg>,
    ctx: Context,
    /// Changes at every folder change: requests of the old one still queued are discarded.
    /// One for all the loaders (`GENERATION`).
    generation: Arc<AtomicU64>,
    full: Arc<Semaphore>,
    cad: cad_stop::Reads,
    queue: Arc<Mutex<ThumbQueue>>,
    wake: Arc<Notify>,
    /// The folders a Restore all read, from one item to the next (`trash_folders::Run`).
    restoring: trash_folders::Run,
}

impl Drop for Loader {
    fn drop(&mut self) {
        // The slow videos still waiting are not made for a folder left (audit of 9/12).
        let mut q = self.queue.lock().unwrap();
        q.closed = true;
        q.slow.clear();
        drop(q);
        self.wake.notify_waiters();
    }
}

impl Loader {
    pub fn new(rt: Handle, op: Store, base: String, tx: Sender<Msg>, ctx: Context) -> Self {
        let loader = Self {
            rt,
            op,
            base: base.clone(),
            tx,
            ctx,
            generation: GENERATION.clone(),
            full: Arc::new(Semaphore::new(FULL_AT_ONCE)),
            cad: Arc::default(),
            queue: Arc::default(),
            wake: Arc::default(),
            restoring: Arc::default(),
        };
        let cores = std::thread::available_parallelism().map_or(2, |n| n.get());
        // A phone answers one request at a time: more parallel reads are not faster, and the
        // listing of the next folder would wait for all those already started (12 photos from
        // Pictures/To sort: listing of Funny in 2.3 s instead of 0.5).
        // An SFTP server: one connection, and every read already asks for 16 pieces at once.
        let workers = match loader.op {
            Store::Mtp(_) => 2,
            Store::Sftp(_) => 4,
            Store::Ftp(_) => crate::ftp::POOL,
            Store::Dal(_) => cores,
        };
        #[cfg(test)]
        {
            loader.queue.lock().unwrap().workers = workers;
        }
        for _ in 0..workers {
            loader.rt.spawn(thumb_worker(
                loader.op.clone(),
                base.clone(),
                loader.queue.clone(),
                loader.wake.clone(),
                loader.tx.clone(),
                loader.ctx.clone(),
            ));
        }
        loader
    }

    pub fn list(&self, dir: String) {
        #[cfg(test)]
        LISTED.with(|l| l.borrow_mut().push(dir.clone()));
        let (op, tx, ctx, base) = (self.op.clone(), self.tx.clone(), self.ctx.clone(), self.base.clone());
        let task = {
            let dir = dir.clone();
            async move { op.list(&dir).await }
        };
        let (rt, op) = (self.rt.clone(), self.op.clone());
        self.rt.spawn(async move {
            // Separate task: a panic inside OpenDAL becomes an error shown, not an endless spinner.
            let r = rt.spawn(task).await.unwrap_or_else(|e| Err(("error-detail", e.to_string())));
            let listed = r.is_ok();
            let _ = tx.send(Msg::Listed(base.clone(), dir.clone(), r));
            ctx.request_repaint();
            if !listed {
                return;
            }
            // The phone answers: the copies left to it after Cancel (#354).
            if let Store::Mtp(phone) = &op {
                crate::phone_left::tidy(phone, &base, &tx, &ctx).await;
            }
            let said = |names| {
                let _ = tx.send(Msg::CutShort(names));
                ctx.request_repaint();
            };
            crate::job_log::reached(op, dir, said).await;
        });
    }

    /// Asks a server the folder it starts in: `Msg::Home` opens it.
    pub fn home(&self) {
        let op = self.op.clone();
        let (base, tx, ctx) = (self.base.clone(), self.tx.clone(), self.ctx.clone());
        self.rt.spawn(async move {
            let r = match op {
                Store::Sftp(server) => server.home().await,
                Store::Ftp(server) => server.home().await,
                _ => return,
            };
            let _ = tx.send(Msg::Home(base, r));
            ctx.request_repaint();
        });
    }

    pub fn next_generation(&self) -> u64 {
        let generation = self.generation.fetch_add(1, Ordering::Relaxed) + 1;
        self.set_thumb_queue(generation, Vec::new(), Vec::new);
        generation
    }

    /// Replaces the thumbnail queue: positions in the folder's files, the order is the priority.
    /// `files` copies them, once for each generation: the queues after it keep that copy.
    pub fn set_thumb_queue(&self, generation: u64, order: Vec<usize>, files: impl FnOnce() -> Vec<File>) {
        self.queue.lock().unwrap().replace(generation, order, files);
        self.wake.notify_waiters();
    }

    /// The files the thumbnail queue holds for its generation.
    #[cfg(test)]
    pub fn thumb_files(&self) -> Arc<Vec<File>> {
        self.queue.lock().unwrap().files.clone()
    }

    /// The files of the folder changed in place (a file renamed): the next queue copies them again.
    pub fn forget_thumb_files(&self) {
        self.queue.lock().unwrap().files = Arc::default();
    }

    /// Maintenance of this source's thumbnail cache, in the background; then the space limit.
    pub fn maintain(&self, limit: u64) {
        let (op, base) = (self.op.clone(), self.base.clone());
        self.rt.spawn(async move {
            maintain(&op, &base).await;
            thumbcache::trim(limit);
        });
    }

    /// What the viewer plays, and how much of it is copied (see `video_input_copied`).
    pub fn video_input(&self, path: &str, size: u64) -> (crate::mpv::Input, Option<Arc<AtomicU64>>) {
        video_input_copied(self.rt.clone(), &self.op, path, size)
    }

    pub fn store(&self) -> Store {
        self.op.clone()
    }

    /// Reads the sidecars that go with the `photos` of this computer, each time it is called: not
    /// from the window's thread, which thousands of them would stop.
    pub fn sidecars(&self, photos: Vec<String>) -> crate::crypt_job::ReadSides {
        let (rt, op) = (self.rt.clone(), self.op.clone());
        std::sync::Arc::new(move || crate::crypt_job::Sides::of(rt.block_on(crate::sidecar_follow::along(&op, &photos)), &photos, |p| op.local_file(p)))
    }

    /// The same place through `op`: a phone opened anew (#40, `phone_session`).
    pub fn with_store(&self, op: Store) -> Self {
        Self::new(self.rt.clone(), op, self.base.clone(), self.tx.clone(), self.ctx.clone())
    }

    /// Runs `task` on the loader's runtime (`place_watch`: a check of a place).
    pub fn spawn(&self, task: impl std::future::Future<Output = ()> + Send + 'static) {
        self.rt.spawn(task);
    }

    /// Names already in the folder of `to` (its server's home asked first, when it is that), for
    /// the paste of `clip`: the answer gives the folder too.
    pub fn paste_check(&self, clip: transfer::Clip, to: transfer::Dest, check: u64) {
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        self.rt.spawn(async move {
            let r = match transfer::dest_dir(&to).await {
                Ok(dir) => crate::stick::undone(&to.op, &dir, transfer::question(&clip, &to.op, &to.base, &dir).await).await.map(|(found, files)| (dir, found, files)),
                Err(e) => Err(e),
            };
            let _ = tx.send(Msg::PasteCheck(check, r));
            ctx.request_repaint();
        });
    }

    /// Copies or moves `clip` into the folder of `to` (Ctrl+V: the place open; a drop, #362: maybe another).
    pub fn paste(&self, clip: transfer::Clip, to: transfer::Dest, choices: HashMap<String, transfer::Choice>, progress: Arc<transfer::Progress>) {
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        // Now, not when the task starts: the window of the paste is right from its first frame.
        transfer::announce(&clip, &to.op, &to.dir, &progress);
        let work = async move {
            let (gone, r) = transfer::run(&clip, &to.op, &to.base, &to.dir, &choices, &progress).await;
            for path in &gone {
                thumbcache::delete(&clip.base, path);
            }
            let _ = tx.send(Msg::Pasted(gone, r));
            ctx.request_repaint();
            // The undo after the end, not before: it looks at every file arrived, seconds for a
            // folder of many files on a slow disk, and the end waited for it (audit 6/12, F.4).
            // Undo waits for it (`App::undo_after_paste`).
            crate::file_undo::seal(&clip, &to.op, &to.base, &progress).await;
            ctx.request_repaint();
        };
        #[cfg(test)]
        let work = source::held_half_way(work);
        self.rt.spawn(work);
    }

    pub fn deletion(&self, path: &str, local_permanent: bool, remote: crate::settings::RemoteDelete, check: crate::recycle_bin::Check) -> source::Deletion {
        self.op.deletion(path, local_permanent, remote, check)
    }

    /// `Store::bin_off` of `path`.
    pub fn bin_off(&self, path: &str) -> Option<crate::recycle_bin::Off> {
        self.op.bin_off(path)
    }

    pub fn rename(&self, path: String, new_name: String) {
        let (op, base, tx, ctx) = (self.op.clone(), self.base.clone(), self.tx.clone(), self.ctx.clone());
        self.rt.spawn(async move {
            let r = crate::stick::undone(&op, &path, crate::sidecar_follow::rename(&op, &path, &new_name).await).await;
            let _ = tx.send(at(&base, Msg::Renamed(path, r)));
            ctx.request_repaint();
        });
    }

    pub fn make_folder(&self, path: String) {
        let (op, base, tx, ctx) = (self.op.clone(), self.base.clone(), self.tx.clone(), self.ctx.clone());
        self.rt.spawn(async move {
            let r = crate::stick::undone(&op, &path, op.create_dir(&path).await).await;
            let _ = tx.send(at(&base, Msg::MadeFolder(path, r)));
            ctx.request_repaint();
        });
    }

    /// The subtitle files beside the video `path` on a phone or a server (#193), copied to this
    /// computer for its player (`subtitle_files::copies`).
    pub fn copy_subtitles(&self, path: String, files: Vec<(String, crate::subtitle_files::Beside)>) {
        let (op, tx, ctx) = (self.op.clone(), self.tx.clone(), self.ctx.clone());
        self.rt.spawn(async move {
            let copies = crate::subtitle_files::copies(&op, files, crate::subtitle_files::COPIED_MAX).await;
            if !copies.is_empty() {
                let _ = tx.send(Msg::Subtitles(path, copies));
                ctx.request_repaint();
            }
        });
    }

    /// Each model `path` read (with the files next to it) and written to `to` as `kind`, one after
    /// the other (a phone reads one file at a time, and a model can take much memory).
    /// Export as a 3D model, with how far it is and Cancel in `progress` (`model_export_job`, #312).
    pub fn export_models(&self, jobs: Vec<(String, String)>, kind: crate::model_export::Kind, progress: Arc<crate::model_export_job::Progress>) {
        let (op, tx, ctx) = (self.op.clone(), self.tx.clone(), self.ctx.clone());
        let send = move |r| {
            let _ = tx.send(Msg::Exported(r));
            ctx.request_repaint();
        };
        self.rt.spawn(crate::model_export_job::run(op, jobs, kind, progress, send));
    }

    /// Two CAD drawings read and compared (#143, `cad_compare`), for the viewer; `names` of the
    /// comparison's three layers.
    pub fn compare_drawings(&self, paths: [String; 2], names: [String; 3]) {
        let (op, tx, ctx) = (self.op.clone(), self.tx.clone(), self.ctx.clone());
        self.rt.spawn(async move {
            let mut read = Vec::new();
            for path in &paths {
                let sibling = siblings(op.clone(), path.clone());
                let r = match op.read(path).await {
                    Ok(bytes) => {
                        let path = path.clone();
                        tokio::task::spawn_blocking(move || crate::cad::read_with(&bytes, &path, &sibling)).await.unwrap_or_else(|e| Err(e.to_string()))
                    }
                    Err((_, detail)) => Err(detail),
                };
                match r {
                    Ok(d) => read.push(Arc::new(d)),
                    Err(e) => {
                        let _ = tx.send(Msg::Compared(Err(format!("{}\u{1}{e}", crate::source::name(path)))));
                        ctx.request_repaint();
                        return;
                    }
                }
            }
            let (first, second) = (read[0].clone(), read[1].clone());
            let r = tokio::task::spawn_blocking(move || {
                let drawing = Arc::new(crate::cad_compare::compare(&first, &second, names));
                crate::cad_compare::Compared { changes: crate::cad_compare::changes(&drawing), drawing, first, second, paths }
            })
            .await
            .map_err(|e| e.to_string());
            let _ = tx.send(Msg::Compared(r));
            ctx.request_repaint();
        });
    }

    /// A new file written whole (an image saved in another format), under a name the listing
    /// shows free: taken since, the file is never replaced, the new one goes under the first name
    /// free then (D17, `replace::write_beside`); the path written is in `Msg::Saved`. `stop` ends it,
    /// the file cut short removed (`save_stop`).
    pub fn save(&self, path: String, data: Arc<Vec<u8>>, stop: crate::save_stop::Stop) {
        let (op, base, tx, ctx) = (self.op.clone(), self.base.clone(), self.tx.clone(), self.ctx.clone());
        self.rt.spawn(async move {
            let r = crate::save_stop::write_beside(&op, &path, data.to_vec(), &stop).await;
            let _ = tx.send(Msg::Saved(base, path, r));
            ctx.request_repaint();
        });
    }

    /// Whether no picture is being read for the viewer: all that `load_full` sends of one was sent.
    #[cfg(test)]
    pub fn full_ended(&self) -> bool {
        self.full.available_permits() == FULL_AT_ONCE
    }

    /// Full-resolution image for the viewer. A picture too large for the memory is not decoded
    /// (over 32 MB not read past the header that tells so), unless `wanted` opens it
    /// (`view_memory::opens`): the viewer shows a card with Open anyway. `listed`: from the listing.
    pub fn load_full(&self, generation: u64, index: usize, path: String, listed: Option<File>, wanted: crate::view_memory::Wanted) {
        let (op, tx, ctx, anyway) = (self.op.clone(), self.tx.clone(), self.ctx.clone(), crate::view_memory::opens(&self.base, &path, wanted));
        let base = self.base.clone();
        let (current, stop) = (self.generation.clone(), self.stop_of(index, &path));
        let left = move || stop.load(Ordering::Relaxed) || current.load(Ordering::Relaxed) != generation;
        let permits = self.full.clone();
        self.rt.spawn(async move {
            let _permit = permits.acquire_owned().await;
            if left() {
                return;
            }
            // A video is not read whole: libmpv opens it.
            let image = match () {
                _ if decode::is_played(&path) => {
                    let _place = if slow_video(&op, &path) { SLOW.acquire().await.ok() } else { None };
                    match op.size(&path).await {
                        Ok(size) => video_still(&op, &path, size, 0).await.map(decode::to_color_image),
                        Err(e) => Err(with_id(e)),
                    }
                }
                // A PDF is drawn by the engine, from its file (#396).
                #[cfg(feature = "pdf")]
                _ if decode::is_pdf(&path) => pdf_load::first_page(&op, &base, &path, listed.as_ref(), &tx, &ctx).await,
                _ => {
                    let (tx, ctx, left) = (tx.clone(), ctx.clone(), left.clone());
                    let (sibling, local) = (siblings(op.clone(), path.clone()), crate::occt::local(&op, &path));
                    match crate::view_memory::read(&op, &path, listed.as_ref(), crate::view_memory::Use::View, anyway).await {
                        Ok(bytes) => tokio::task::spawn_blocking(move || {
                            if crate::cad::is_cad(&path) {
                                let drawing = viewer_drawing(&bytes, &path, &sibling, wanted, crate::view_memory::drawings())?;
                                let image = decode::cad_render(&drawing, decode::CAD_SIDE, None)?;
                                let _ = tx.send(Msg::Drawing { generation, index, drawing });
                                ctx.request_repaint();
                                return Ok(decode::to_color_image(image::DynamicImage::ImageRgba8(image)));
                            }
                            if !crate::model::is_model(&path) {
                                let _ = tx.send(Msg::RealName(path.clone(), crate::inside::real_name(&bytes, &path).into_owned()));
                                let pages = crate::tiff_file::count(&bytes, &path);
                                if let Some(pages) = pages {
                                    let _ = tx.send(Msg::Paged(path.clone(), pages));
                                }
                                if crate::edit::save::animated(&bytes, &path) {
                                    let _ = tx.send(Msg::Animated(path.clone()));
                                    if pages.is_none() {
                                        frames(bytes.clone(), path.clone(), tx.clone(), ctx.clone());
                                    }
                                }
                                if let Some(start) = crate::motion::video_start(&bytes) {
                                    let _ = tx.send(Msg::Motion(path.clone(), Arc::new(bytes[start..].to_vec())));
                                }
                                // Also when it is none: a file written again without its tags (a panorama
                                // saved upside down) loses the one read before (audit 27/11 V.3).
                                let _ = tx.send(Msg::Pano(path.clone(), crate::pano::detect(&bytes)));
                                return paged(&base, &path, bytes, (wanted, anyway), &tx);
                            }
                            let parse = || crate::occt::from_file(local, || crate::model::parse_with(&bytes, &path, &sibling));
                            let mesh = Arc::new(crate::occt_engine::stopping_when(left, parse)?);
                            // Shown only until the viewer's graphics card takes over (and in the slideshow):
                            // small, so that preparing the neighbours does not take every core while turning.
                            let image = crate::render3d::render(&mesh, &Default::default(), 960, 720, 2);
                            let _ = tx.send(Msg::Mesh { generation, index, mesh });
                            ctx.request_repaint();
                            Ok(decode::to_color_image(image::DynamicImage::ImageRgba8(image)))
                        })
                        .await
                        .unwrap_or_else(|e| Err(e.to_string())),
                        Err(e) => Err(e.message(with_id)),
                    }
                }
            };
            // A CAD model stopped (`cad_stop`): no error of it is shown.
            if image.is_err() && left() {
                return;
            }
            // Its halved copies made here, not on the window's thread (`mipmap`).
            let (image, halves) = tokio::task::spawn_blocking(move || {
                let halves = image.as_ref().map(crate::mipmap::picture_halves).unwrap_or_default();
                (image, halves)
            })
            .await
            .unwrap_or_else(|e| (Err(e.to_string()), Vec::new()));
            let _ = tx.send(Msg::Loaded { generation, index, thumb: false, image, halves });
            ctx.request_repaint();
        });
    }
}

/// A drawing read for the viewer (`Loader::load_full`), with the pictures next to it, `wanted`
/// shown or prepared in advance as a neighbour; its pictures charged in `held`, where one prepared
/// in advance must fit (M15.1B).
fn viewer_drawing(bytes: &[u8], path: &str, sibling: crate::model::Sibling, wanted: crate::view_memory::Wanted, held: &Arc<crate::view_memory::Drawings>) -> Result<Arc<crate::cad::Drawing>, String> {
    let d = crate::cad::read_with(bytes, path, sibling)?;
    Ok(Arc::new(crate::view_memory::charged(d, path, wanted, held)?))
}

/// The picture of the file `path` of the source `base`; of a TIFF with several pages the first,
/// the others sent to the viewer to be read as they are shown, unless it is a neighbour
/// (`wanted`) whose file is large: read again once it is shown (`App::pages_missing`).
fn paged(base: &str, path: &str, bytes: Vec<u8>, (wanted, anyway): (crate::view_memory::Wanted, bool), tx: &Sender<Msg>) -> Result<egui::ColorImage, String> {
    let pages = match crate::frames::Pages::new(base, path, bytes) {
        Ok(pages) => pages,
        Err(bytes) => return decode::decode(&bytes, path),
    };
    let image = pages.decode(0, anyway);
    // Before `Msg::Loaded`: a first page that cannot be read is the page's error, not the file's.
    if wanted != crate::view_memory::Wanted::Ahead || pages.file_size() as u64 <= crate::view_memory::ONCE {
        let _ = tx.send(Msg::Frames(path.to_string(), Arc::new(crate::frames::Sequence::Pages(Box::new(pages)))));
    }
    image
}

/// The frames of an animated image, read apart: the first is shown meanwhile.
fn frames(bytes: Vec<u8>, path: String, tx: Sender<Msg>, ctx: Context) {
    tokio::task::spawn_blocking(move || {
        if let Some(seq) = crate::frames::read(&bytes, &path) {
            let _ = tx.send(Msg::Frames(path, Arc::new(seq)));
            ctx.request_repaint();
        }
    });
}

/// `m`, about paths of the source `base` (`Msg::At`).
fn at(base: &str, m: Msg) -> Msg {
    Msg::At(base.to_string(), Box::new(m))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::replace::{replace, turned, undo, write_whole};
    use super::delete::{first_unseen, goes_on};
    use crate::source::{Deletion, TRASH_DIR};

    /// A made-up picture of 2 × 2 pixels of one colour, `n` of 256, as a PNG.
    fn made_up_png(n: u8) -> Vec<u8> {
        let mut png = Vec::new();
        image::RgbaImage::from_pixel(2, 2, image::Rgba([n, 255 - n, 7, 255])).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        png
    }

    /// M15.1B: the viewer holds the drawing shown and up to six near it, prepared in advance
    /// (`AROUND`), and each held up to its own `cad_image::MAX_BYTES` of pictures: 1.8 GB
    /// together. Now the pictures of all the drawings held stay within one cap
    /// (`view_memory::DRAWINGS`, here a made-up one): the drawing shown is read whole as before,
    /// one near it whose pictures do not fit is not prepared, one without pictures always is, and
    /// the bytes come back when a drawing is let go.
    #[test]
    fn m15_1b_drawings_near_share_one_cap() {
        use crate::view_memory::{Drawings, Wanted, picture_bytes};
        let names: Vec<String> = (0..6).map(|i| format!("p{i}.png")).collect();
        let model: Vec<&str> = names.iter().map(String::as_str).collect();
        let dxf = crate::cad_image::tests::sheets_placing(&model, &[("A", &model[..3])]);
        // A picture whose file is not there: drawn as its frame, no bytes of pictures.
        let bare = crate::cad_image::tests::sheets_placing(&["missing.png"], &[]);
        let next = |n: &str| names.iter().position(|m| m == n).map(|i| made_up_png(40 * i as u8));
        let one = picture_bytes(&crate::cad::read_with(&dxf, "a.dxf", &next).unwrap());
        assert!(one > 0, "pictures of a drawing");
        let held = Drawings::new(one * 3 / 2);
        let shown = viewer_drawing(&dxf, "a.dxf", &next, Wanted::Shown, &held).expect("the drawing shown");
        assert_eq!((picture_bytes(&shown), shown.pictures_left_out), (one, false), "the drawing shown, read whole");
        let near: Vec<_> = ["b.dxf", "c.dxf"].iter().filter_map(|p| viewer_drawing(&dxf, p, &next, Wanted::Ahead, &held).ok()).collect();
        let all: usize = std::iter::once(&shown).chain(&near).map(|d| picture_bytes(d)).sum();
        assert!(all <= one * 3 / 2, "{} drawings held with {all} bytes of pictures, over the cap of {}", near.len() + 1, one * 3 / 2);
        let e = viewer_drawing(&dxf, "b.dxf", &next, Wanted::Ahead, &held).err().unwrap_or_default();
        assert!(crate::view_memory::not_ahead(&e), "{e}");
        let without = viewer_drawing(&bare, "d.dxf", &next, Wanted::Ahead, &held);
        assert!(without.is_ok(), "a drawing without pictures not prepared: {:?}", without.err());
        drop((shown, near));
        assert_eq!(held.used(), 0, "bytes not given back");
        assert!(viewer_drawing(&dxf, "b.dxf", &next, Wanted::Ahead, &held).is_ok(), "a drawing near, with room again");
    }

    /// #432 (b): the deletion goes on after an item done, or cancelled in Windows' own question
    /// (No on a file too big for the Recycle Bin); any other error stops it.
    #[test]
    fn deletion_goes_on_after_a_cancel() {
        let cancelled = r#"Error during a `trash` operation: Os { code: -2144927744, description: "windows error: C:\\a.png: the operation was cancelled (0x80270000)" }"#;
        assert!(goes_on(&Ok(())));
        assert!(goes_on(&Err(("error-detail", cancelled.to_string()))));
        assert!(!goes_on(&Err(("error-detail", "Permission denied (os error 13)".to_string()))));
    }

    /// Issue #47: a temporary copy made by Windows (a phone photo opened from File Explorer) is
    /// never saved over: the change would not reach the phone. Save as… is offered instead. The names are made up.
    #[test]
    fn replace_refused_on_windows_temp_copy() {
        let dir = std::env::temp_dir().join(format!("eyecansee-inetcache-{}", std::process::id()));
        let p = dir.join("Microsoft").join("Windows").join("INetCache").join("IE").join("MADEUP01");
        std::fs::create_dir_all(&p).unwrap();
        std::fs::write(p.join("a[1].jpg"), b"copy").unwrap();
        std::fs::write(dir.join("b.jpg"), b"normal").unwrap();
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let path = "Microsoft/Windows/INetCache/IE/MADEUP01/a[1].jpg";
        let rt = tokio::runtime::Runtime::new().unwrap();
        assert_eq!(rt.block_on(replace(&op, path, b"new".to_vec(), Deletion::Permanent)).unwrap_err().0, "error-save-temp-copy");
        assert_eq!(std::fs::read(p.join("a[1].jpg")).unwrap(), b"copy");
        assert_eq!(std::fs::read_dir(&p).unwrap().count(), 1);
        let loader = Loader::new(rt.handle().clone(), op, String::new(), std::sync::mpsc::channel().0, egui::Context::default());
        assert_eq!(loader.no_overwrite(path), Some("save-temp-copy"));
        assert_eq!(loader.no_overwrite("b.jpg"), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Issue #45: under gvfs Save never renames: refused before anything is written, the original
    /// as it was, nothing hidden beside it; Save as… is offered instead (`no_overwrite`). gvfs is
    /// only on Linux, and Windows allows no ':' in a folder name.
    #[cfg(unix)]
    #[test]
    fn replace_refused_under_gvfs() {
        let dir = std::env::temp_dir().join(format!("eyecansee-gvfs-{}", std::process::id()));
        let p = dir.join("gvfs").join("mtp:host=Phone_ABCD1234EFGH").join("DCIM");
        std::fs::create_dir_all(&p).unwrap();
        std::fs::write(p.join("a.jpg"), b"original").unwrap();
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let path = "gvfs/mtp:host=Phone_ABCD1234EFGH/DCIM/a.jpg";
        let rt = tokio::runtime::Runtime::new().unwrap();
        for how in [Deletion::TrashFolder, Deletion::Permanent, Deletion::SystemTrash] {
            assert_eq!(rt.block_on(replace(&op, path, b"new".to_vec(), how)).unwrap_err().0, "error-save-gvfs");
        }
        assert_eq!(std::fs::read(p.join("a.jpg")).unwrap(), b"original");
        assert_eq!(std::fs::read_dir(&p).unwrap().count(), 1);
        let loader = Loader::new(rt.handle().clone(), op, String::new(), std::sync::mpsc::channel().0, egui::Context::default());
        assert_eq!(loader.no_overwrite(path), Some("save-gvfs"));
        assert!(!loader.can_overwrite(path));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Saving over an image: the new file takes the name, the original goes as asked under its own
    /// name ("a (2).png" when the trash already has one), nothing hidden stays. A failed step puts
    /// the original back; a source that cannot rename gets nothing written.
    #[test]
    fn replace_steps() {
        #[cfg(unix)]
        crate::test_skip::as_a_user();
        let dir = std::env::temp_dir().join(format!("eyecansee-replace-{}", std::process::id()));
        let (p, trash) = (dir.join("p"), dir.join("p").join(TRASH_DIR));
        std::fs::create_dir_all(&trash).unwrap();
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let rt = tokio::runtime::Runtime::new().unwrap();
        let hidden = || {
            std::fs::read_dir(&p).unwrap().filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.contains(".eyecansee-")).collect::<Vec<_>>()
        };
        std::fs::write(p.join("a.png"), b"old").unwrap();
        std::fs::write(trash.join("a.png"), b"older").unwrap();
        // An original left next to its new version by a save cut short goes first.
        std::fs::write(p.join(".a.png.eyecansee-old"), b"stale").unwrap();
        rt.block_on(replace(&op, "p/a.png", b"new".to_vec(), Deletion::TrashFolder)).unwrap();
        assert_eq!(std::fs::read(p.join("a.png")).unwrap(), b"new");
        assert_eq!(std::fs::read(trash.join("a (2).png")).unwrap(), b"stale");
        assert_eq!(std::fs::read(trash.join("a (3).png")).unwrap(), b"old");
        assert!(hidden().is_empty());
        rt.block_on(replace(&op, "p/a.png", b"newer".to_vec(), Deletion::Permanent)).unwrap();
        assert_eq!(std::fs::read(p.join("a.png")).unwrap(), b"newer");
        assert_eq!(std::fs::read_dir(&trash).unwrap().count(), 3);
        assert!(hidden().is_empty());

        // A step failed half way: the original back under its name, the new file gone.
        let (new, old) = source::save_names("p/a.png");
        std::fs::rename(p.join("a.png"), p.join(".a.png.eyecansee-old")).unwrap();
        std::fs::write(p.join(".a.png.eyecansee-new"), b"half").unwrap();
        rt.block_on(undo(&op, "p/a.png", &new, &old));
        assert_eq!(std::fs::read(p.join("a.png")).unwrap(), b"newer");
        assert!(hidden().is_empty());

        // The second name of the system trash flow: a link (or copy), never over a file.
        rt.block_on(op.link_or_copy("p/a.png", "p/b.png")).unwrap();
        assert_eq!(std::fs::read(p.join("b.png")).unwrap(), b"newer");
        assert!(rt.block_on(op.link_or_copy("p/a.png", "p/b.png")).is_err());

        // Nothing can be written in the folder: the original stays as it was.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o555)).unwrap();
            assert!(rt.block_on(replace(&op, "p/a.png", b"x".to_vec(), Deletion::Permanent)).is_err());
            assert_eq!(std::fs::read(p.join("a.png")).unwrap(), b"newer");
            assert!(hidden().is_empty());
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        }

        std::fs::remove_dir_all(&dir).unwrap();
    }

    // Tests by hand of "Save" with the real `replace`, as the app does it (`tools/test-save.sh`
    // runs the local ones). Each works in a new folder, left there to look at the files: under
    // `EYECANSEE_SAVE_OUT` if set, otherwise the system's temporary folder.
    //   cargo test --release save_live_ -- --ignored --nocapture
    //   EYECANSEE_SAVE_DIR=/run/media/<user>/<stick> cargo test --release save_live_dir -- --ignored --nocapture
    //   EYECANSEE_MTP=<serial> cargo test --release mtp_save_live -- --ignored --nocapture
    //   EYECANSEE_GVFS_FILE=<a test JPEG under /run/user/<uid>/gvfs/…> cargo test --release save_live_gvfs -- --ignored --nocapture

    use crate::transform::{Op, Turn};
    use std::path::{Path, PathBuf};

    /// A new folder for one test, and a store with its root there.
    fn live_dir(parent: Option<PathBuf>, name: &str) -> (PathBuf, Store) {
        let parent = parent.or_else(|| std::env::var_os("EYECANSEE_SAVE_OUT").map(PathBuf::from)).unwrap_or_else(std::env::temp_dir);
        let dir = parent.join(format!("eyecansee-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        println!("{name}: {}", dir.display());
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        (dir, op)
    }

    /// Saving as the grid does: read, turned (`SKIPPED` if not possible), written over itself.
    fn save(rt: &tokio::runtime::Runtime, op: &Store, path: &str, turn: Turn, how: Deletion) -> Result<(), source::Error> {
        rt.block_on(async {
            let (data, _) = turned(op, path, (turn, None), false).await?;
            replace(op, path, data, how).await
        })
    }

    fn hidden_in(dir: &Path) -> Vec<String> {
        std::fs::read_dir(dir).unwrap().filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.contains(".eyecansee-")).collect()
    }

    /// A photo-like picture (gradients and noise), so that a lossy step would show.
    fn picture(w: u32, h: u32) -> DynamicImage {
        let mut seed = 12345u32;
        DynamicImage::ImageRgb8(image::RgbImage::from_fn(w, h, |x, y| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
            let n = (seed >> 24) as u8 / 8;
            image::Rgb([(x * 255 / w) as u8 ^ n, (y * 255 / h) as u8, ((x + y) % 256) as u8])
        }))
    }

    use image::DynamicImage;

    fn encode(img: &DynamicImage, format: image::ImageFormat) -> Vec<u8> {
        let mut v = Vec::new();
        img.write_to(&mut std::io::Cursor::new(&mut v), format).unwrap();
        v
    }

    /// A JPEG with EXIF: orientation 6 (to be turned clockwise), camera model, date taken, GPS.
    fn jpeg_with_exif(img: &DynamicImage) -> Vec<u8> {
        use exif::{Field, In, Rational, Tag, Value};
        let field = |tag, value| Field { tag, ifd_num: In::PRIMARY, value };
        let fields = [
            field(Tag::Orientation, Value::Short(vec![6])),
            field(Tag::Model, Value::Ascii(vec![b"Test Camera".to_vec()])),
            field(Tag::DateTimeOriginal, Value::Ascii(vec![b"2026:10:24 10:00:00".to_vec()])),
            field(Tag::GPSLatitudeRef, Value::Ascii(vec![b"N".to_vec()])),
            field(Tag::GPSLatitude, Value::Rational(vec![(45, 1).into(), (30, 1).into(), Rational::from((0, 1))])),
        ];
        let mut writer = exif::experimental::Writer::new();
        for f in &fields {
            writer.push_field(f);
        }
        let mut tiff = std::io::Cursor::new(Vec::new());
        writer.write(&mut tiff, false).unwrap();
        let mut jpeg = encode(img, image::ImageFormat::Jpeg);
        let app1 = [&[0xFF, 0xE1][..], &((2 + 6 + tiff.get_ref().len()) as u16).to_be_bytes(), b"Exif\0\0", tiff.get_ref()].concat();
        jpeg.splice(2..2, app1);
        jpeg
    }

    /// The test files: JPEG 1024×768 (turned without loss) and 1001×751 (encoded again), PNG,
    /// animated WebP, APNG, two-page TIFF, JPEG with EXIF 6 and GPS, and a JPEG followed by a
    /// video as a Motion Photo is.
    fn fixtures(dir: &Path) {
        let small = picture(8, 8);
        let png = encode(&small, image::ImageFormat::Png);
        let jpeg = encode(&picture(1024, 768), image::ImageFormat::Jpeg);
        let files: [(&str, Vec<u8>); 8] = [
            ("even.jpg", jpeg.clone()),
            ("odd.jpg", encode(&picture(1001, 751), image::ImageFormat::Jpeg)),
            ("plain.png", encode(&picture(300, 200), image::ImageFormat::Png)),
            ("animated.webp", crate::encode::tests::animated_webp(&small)),
            ("animated.png", crate::encode::tests::apng(&png)),
            ("pages.tif", crate::encode::tests::tiff_pages(&small)),
            ("exif6.jpg", jpeg_with_exif(&picture(1024, 768))),
            ("motion.jpg", [jpeg.as_slice(), b"\0\0\0\x18ftypmp42\0\0\0\0isommp42", &[7; 4096]].concat()),
        ];
        for (name, data) in files {
            std::fs::write(dir.join(name), data).unwrap();
        }
    }

    fn check_trash(dir: Option<PathBuf>) {
        let (dir, op) = live_dir(dir, "save-trash");
        fixtures(&dir);
        let original = std::fs::read(dir.join("even.jpg")).unwrap();
        save(&tokio::runtime::Runtime::new().unwrap(), &op, "even.jpg", Turn::default().then(Op::Cw), Deletion::SystemTrash).unwrap();
        assert!(hidden_in(&dir).is_empty(), "hidden files left");
        let items = crate::test_live::trashed(&dir);
        assert_eq!(items.iter().map(|i| i.name.to_string_lossy().into_owned()).collect::<Vec<_>>(), ["even.jpg"], "in the trash under its own name");
        // Back from the trash, where the saved image makes room for it.
        std::fs::rename(dir.join("even.jpg"), dir.join("even-saved.jpg")).unwrap();
        trash::os_limited::restore_all(items).unwrap();
        assert_eq!(std::fs::read(dir.join("even.jpg")).unwrap(), original, "restored byte for byte");
        let left = crate::test_live::trashed(&dir);
        if !left.is_empty() {
            trash::os_limited::purge_all(left).unwrap();
        }
    }

    /// Issue #91: an original left by an earlier save cut short goes to the system trash under a
    /// free name one can see, not deleted for good; the image saved now goes there under its own.
    fn check_trash_leftover(dir: Option<PathBuf>) {
        let (dir, op) = live_dir(dir, "save-trash-leftover");
        fixtures(&dir);
        std::fs::write(dir.join(".even.jpg.eyecansee-old"), b"an earlier original").unwrap();
        save(&tokio::runtime::Runtime::new().unwrap(), &op, "even.jpg", Turn::default().then(Op::Cw), Deletion::SystemTrash).unwrap();
        assert!(hidden_in(&dir).is_empty(), "hidden files left");
        let items = crate::test_live::trashed(&dir);
        let mut names = items.iter().map(|i| i.name.to_string_lossy().into_owned()).collect::<Vec<_>>();
        names.sort();
        assert_eq!(names, ["even (2).jpg", "even.jpg"], "both originals in the trash, under names one can see");
        trash::os_limited::purge_all(items).unwrap();
    }

    fn check_lossless(dir: Option<PathBuf>) {
        let (dir, op) = live_dir(dir, "save-lossless");
        fixtures(&dir);
        let rt = tokio::runtime::Runtime::new().unwrap();
        let decoded = |name: &str| crate::decode::decode_full(&std::fs::read(dir.join(name)).unwrap(), name).unwrap().to_rgb8();
        let before = decoded("even.jpg");
        for _ in 0..4 {
            save(&rt, &op, "even.jpg", Turn::default().then(Op::Cw), Deletion::Permanent).unwrap();
        }
        assert!(before == decoded("even.jpg"), "four quarter turns: same pixels");
        // EXIF 6: shown upright and turned once more; then upright with no orientation left,
        // model, date and GPS still there.
        let mut expected = crate::decode::decode_full(&std::fs::read(dir.join("exif6.jpg")).unwrap(), "x.jpg").unwrap();
        let turn = Turn::default().then(Op::Cw);
        turn.apply(&mut expected);
        save(&rt, &op, "exif6.jpg", turn, Deletion::Permanent).unwrap();
        let saved = std::fs::read(dir.join("exif6.jpg")).unwrap();
        let got = crate::decode::decode_full(&saved, "x.jpg").unwrap().to_rgb8();
        assert_eq!(got.dimensions(), expected.to_rgb8().dimensions());
        let diff = got.pixels().zip(expected.to_rgb8().pixels()).map(|(a, b)| (0..3).map(|c| (a[c] as i32 - b[c] as i32).abs()).max().unwrap()).max().unwrap();
        assert!(diff <= 3, "pixels differ by {diff}");
        let exif = exif::Reader::new().read_from_container(&mut std::io::Cursor::new(&saved)).unwrap();
        let get = |tag| exif.get_field(tag, exif::In::PRIMARY).map(|f| f.display_value().to_string());
        assert!(get(exif::Tag::Orientation).is_none_or(|o| o == "row 0 at top and column 0 at left"), "orientation {:?}", get(exif::Tag::Orientation));
        assert!(get(exif::Tag::Model).is_some() && get(exif::Tag::DateTimeOriginal).is_some() && get(exif::Tag::GPSLatitude).is_some());
        // Not a multiple of the blocks: encoded again, still turned.
        save(&rt, &op, "odd.jpg", Turn::default().then(Op::Cw), Deletion::Permanent).unwrap();
        assert_eq!(decoded("odd.jpg").dimensions(), (751, 1001));
        assert!(hidden_in(&dir).is_empty());
    }

    fn check_excluded(dir: Option<PathBuf>) {
        let (dir, op) = live_dir(dir, "save-excluded");
        fixtures(&dir);
        let rt = tokio::runtime::Runtime::new().unwrap();
        for name in ["animated.webp", "animated.png", "motion.jpg"] {
            let before = std::fs::read(dir.join(name)).unwrap();
            let r = save(&rt, &op, name, Turn::default().then(Op::Cw), Deletion::Permanent);
            assert_eq!(r.map_err(|e| e.0), Err(SKIPPED), "{name}");
            assert_eq!(std::fs::read(dir.join(name)).unwrap(), before, "{name} unchanged");
        }
        assert!(hidden_in(&dir).is_empty());
    }

    fn check_recover(dir: Option<PathBuf>) {
        let (dir, op) = live_dir(dir, "save-recover");
        std::fs::write(dir.join(".x.jpg.eyecansee-old"), b"the original").unwrap();
        std::fs::write(dir.join("y.jpg"), b"y").unwrap();
        std::fs::write(dir.join(".y.jpg.eyecansee-new"), b"half written").unwrap();
        let l = tokio::runtime::Runtime::new().unwrap().block_on(op.list("")).unwrap();
        assert_eq!(l.files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), ["x.jpg", "y.jpg"]);
        assert_eq!(std::fs::read(dir.join("x.jpg")).unwrap(), b"the original");
        assert!(hidden_in(&dir).is_empty());
    }

    /// Issue #45 on a real gvfs mount (a phone opened by the file manager): Save is refused with
    /// every deletion, the file keeps its bytes and nothing hidden appears beside it. Use a test file
    /// copied there on purpose; its SHA-256 can be compared before and after with `sha256sum`.
    #[test]
    #[ignore = "needs a file on a gvfs mount: EYECANSEE_GVFS_FILE"]
    fn save_live_gvfs() {
        let file = crate::test_live::gvfs("EYECANSEE_GVFS_FILE");
        let before = std::fs::read(&file).unwrap();
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root("/")).unwrap());
        let path = file.to_string_lossy().trim_start_matches('/').to_string();
        let rt = tokio::runtime::Runtime::new().unwrap();
        for how in [Deletion::TrashFolder, Deletion::Permanent, Deletion::SystemTrash] {
            let r = save(&rt, &op, &path, Turn::default().then(Op::Cw), how);
            println!("{how:?}: {r:?}");
            assert_eq!(r.unwrap_err().0, "error-save-gvfs");
        }
        assert_eq!(std::fs::read(&file).unwrap(), before);
        assert!(hidden_in(file.parent().unwrap()).is_empty());
    }

    /// Local disk with the system trash, on Linux one of the test's own: the original goes there under
    /// its own name and comes back identical; only the items of this test are taken out of the trash.
    #[test]
    #[ignore = "uses the system trash (on Linux its own)"]
    fn save_live_trash() {
        if crate::audit_family_1::own_folder("loader::tests::save_live_trash") {
            return;
        }
        check_trash(None);
    }

    /// Issue #91 with the system trash: see `check_trash_leftover`.
    #[test]
    #[ignore = "uses the system trash (on Linux its own)"]
    fn save_live_trash_leftover() {
        if crate::audit_family_1::own_folder("loader::tests::save_live_trash_leftover") {
            return;
        }
        check_trash_leftover(None);
    }

    /// Four quarter turns of a JPEG give back the same pixels; EXIF 6 ends upright, metadata kept.
    #[test]
    #[ignore = "leaves its files to look at: EYECANSEE_SAVE_OUT"]
    fn save_live_lossless() {
        check_lossless(None);
    }

    /// Animated, multi-page and Motion Photo files are not touched.
    #[test]
    #[ignore = "leaves its files to look at: EYECANSEE_SAVE_OUT"]
    fn save_live_excluded() {
        check_excluded(None);
    }

    /// Read-only folder: the original stays, no hidden file.
    #[test]
    #[ignore = "leaves its files to look at: EYECANSEE_SAVE_OUT"]
    #[cfg(unix)]
    fn save_live_readonly() {
        use std::os::unix::fs::PermissionsExt;
        crate::test_skip::as_a_user();
        let (dir, op) = live_dir(None, "save-readonly");
        fixtures(&dir);
        let before = std::fs::read(dir.join("even.jpg")).unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o555)).unwrap();
        let writable = std::fs::write(dir.join("probe"), b"").is_ok();
        let r = save(&tokio::runtime::Runtime::new().unwrap(), &op, "even.jpg", Turn::default().then(Op::Cw), Deletion::Permanent);
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(!writable, "the folder can be written anyway (root?)");
        assert!(r.is_err());
        assert_eq!(std::fs::read(dir.join("even.jpg")).unwrap(), before);
        assert!(hidden_in(&dir).is_empty());
    }

    /// Hidden files of a save cut short, tidied up when the folder is read.
    #[test]
    #[ignore = "leaves its files to look at: EYECANSEE_SAVE_OUT"]
    fn save_live_recover() {
        check_recover(None);
    }

    /// The same on a folder given by `EYECANSEE_SAVE_DIR`, for a stick (exFAT: no hard links, so
    /// the system trash flow copies; its trash is the stick's own).
    #[test]
    #[ignore = "needs a folder on a stick: EYECANSEE_SAVE_DIR"]
    fn save_live_dir() {
        let dir = PathBuf::from(std::env::var_os("EYECANSEE_SAVE_DIR").expect("EYECANSEE_SAVE_DIR not set"));
        check_trash(Some(dir.clone()));
        check_lossless(Some(dir.clone()));
        check_excluded(Some(dir.clone()));
        check_recover(Some(dir));
    }

    /// `f` done on the phone, its time printed; its error, with `what` it was.
    fn timed(what: &str, f: impl FnOnce() -> Result<(), source::Error>) -> Result<(), String> {
        let t = std::time::Instant::now();
        let r = f();
        println!("{what}: {r:?} in {:.2} s", t.elapsed().as_secs_f32());
        r.map_err(|e| format!("{what}: {e:?}"))
    }

    /// The listing after a delete on the phone: on Windows (WPD) the listing of `DCIM` asked right
    /// after the deletion of its trash folder took 301 s (POCO X7 Pro, 2026-10-28). What hangs:
    /// a file, a folder, the parent's listing or any listing?
    #[test]
    #[ignore = "needs the phone, EYECANSEE_MTP=<serial>"]
    fn mtp_delete_then_list() {
        let serial = std::env::var("EYECANSEE_MTP").expect("EYECANSEE_MTP not set");
        let rt = tokio::runtime::Runtime::new().unwrap();
        let op = Store::Mtp(Arc::new(crate::mtp::Phone::new(&serial)));
        let root = rt.block_on(op.list("")).unwrap();
        let dir = format!("{}EyeCanSee-delete-test/", root.dirs[0]);
        let other = format!("{}DCIM/", root.dirs[0]);
        println!("mtp_delete_then_list: {dir}");
        let jpeg = encode(&picture(640, 480), image::ImageFormat::Jpeg);
        let list = |d: &str| rt.block_on(op.list(d)).map(|_| ());
        let delete = |path: String, how| rt.block_on(op.delete(&path, how));
        let write = |names: &[&str]| -> Result<(), source::Error> { names.iter().try_for_each(|n| rt.block_on(write_whole(&op, &format!("{dir}{n}"), jpeg.clone()))) };
        let run = || -> Result<(), String> {
            timed("folders and files made", || {
                rt.block_on(op.create_dir(&dir))?;
                rt.block_on(op.create_dir(&format!("{dir}sub/")))?;
                write(&["f0.jpg", "f1.jpg", "f2.jpg", "sub/s0.jpg", "sub/s1.jpg", "sub/s2.jpg"])
            })?;
            timed("list dir", || list(&dir))?;
            timed("delete f0.jpg", || delete(format!("{dir}f0.jpg"), Deletion::Permanent))?;
            timed("list dir after file", || list(&dir))?;
            timed("delete f1.jpg", || delete(format!("{dir}f1.jpg"), Deletion::Permanent))?;
            timed("list other after file", || list(&other))?;
            timed("delete sub/", || delete(format!("{dir}sub/"), Deletion::Permanent))?;
            timed("list dir after folder", || list(&dir))?;
            timed("two files made again", || write(&["f0.jpg", "f1.jpg"]))?;
            // As in the app on 2026-10-28: files in the folder's trash, the trash listed and its files
            // read (thumbnails), then the trash emptied and the folder listed again.
            for i in 0..3 {
                timed(&format!("trash f{i}.jpg"), || delete(format!("{dir}f{i}.jpg"), Deletion::TrashFolder))?;
            }
            let trash = format!("{dir}{TRASH_DIR}/");
            timed("list trash", || list(&trash))?;
            timed("read trash files", || (0..3).try_for_each(|i| rt.block_on(op.read(&format!("{trash}f{i}.jpg"))).map(|_| ())))?;
            timed("delete trash/", || delete(trash.clone(), Deletion::Permanent))?;
            timed("list dir after trash", || list(&dir))
        };
        // The folder goes also after an error, which is said once it is gone.
        let outcome = run();
        let cleaned = timed("delete dir", || delete(dir.clone(), Deletion::Permanent));
        let listed = timed("list root after folder", || list(&root.dirs[0]));
        outcome.and(cleaned).and(listed).unwrap();
    }

    /// Android's trash on a phone: a hidden ".trashed-<seconds>-<name>" file is shown in the folder's
    /// trash and goes back by renaming, in its own folder (no move: the POCO X7 Pro answered
    /// `GeneralError` to a move into the folder the file was already in, 2026-10-28).
    ///   EYECANSEE_MTP=<serial> cargo test --release mtp_android_trash_live -- --ignored --nocapture
    #[test]
    #[ignore = "needs the phone, EYECANSEE_MTP=<serial>"]
    fn mtp_android_trash_live() {
        let serial = std::env::var("EYECANSEE_MTP").expect("EYECANSEE_MTP not set");
        let rt = tokio::runtime::Runtime::new().unwrap();
        let op = Store::Mtp(Arc::new(crate::mtp::Phone::new(&serial)));
        let root = rt.block_on(op.list("")).unwrap();
        let dir = format!("{}EyeCanSee-android-trash-test/", root.dirs[0]);
        println!("mtp_android_trash_live: {dir}");
        let original = encode(&picture(640, 480), image::ImageFormat::Jpeg);
        let r = rt.block_on(async {
            op.create_dir(&dir).await?;
            write_whole(&op, &format!("{dir}.trashed-1-a.jpg"), original.clone()).await?;
            Ok::<_, source::Error>(())
        });
        let run = || -> Result<(), String> {
            r.clone().map_err(|e| format!("{e:?}"))?;
            let names = |d: &str| {
                let mut v: Vec<String> = rt.block_on(op.names(d)).unwrap().into_iter().collect();
                v.sort();
                v
            };
            let l = rt.block_on(op.list(&dir)).map_err(|e| format!("{e:?}"))?;
            if !l.files.is_empty() || l.trash.as_deref() != Some(format!("{dir}{TRASH_DIR}/").as_str()) {
                return Err(format!("listing: files {:?}, trash {:?}", l.files.len(), l.trash));
            }
            let back = rt.block_on(op.restore(&format!("{dir}.trashed-1-a.jpg"), source::Conflict::Ask)).map_err(|e| format!("restore: {e:?}"))?;
            if back != format!("{dir}a.jpg") || names(&dir) != ["a.jpg"] {
                return Err(format!("restored to {back}, folder {:?}", names(&dir)));
            }
            if rt.block_on(op.read(&back)).map_err(|e| format!("{e:?}"))? != original {
                return Err(format!("{back} differs from the original"));
            }
            rt.block_on(write_whole(&op, &format!("{dir}.trashed-2-a.jpg"), original.clone())).map_err(|e| format!("{e:?}"))?;
            let taken = rt.block_on(op.restore(&format!("{dir}.trashed-2-a.jpg"), source::Conflict::Ask));
            if taken.as_ref().err().map(|e| e.0) != Some("error-exists") {
                return Err(format!("taken name: {taken:?}"));
            }
            let both = rt.block_on(op.restore(&format!("{dir}.trashed-2-a.jpg"), source::Conflict::KeepBoth)).map_err(|e| format!("keep both: {e:?}"))?;
            if both != format!("{dir}a (2).jpg") || names(&dir) != ["a (2).jpg", "a.jpg"] {
                return Err(format!("kept both as {both}, folder {:?}", names(&dir)));
            }
            Ok(())
        };
        let outcome = run();
        let cleaned = rt.block_on(op.delete(&dir, Deletion::Permanent));
        outcome.unwrap();
        cleaned.unwrap();
    }

    /// A name longer than MTP allows (254 UTF-16 units): mtp-rs 0.36 refuses it before sending
    /// anything, and the user reads a plain message. Prints what the app shows, in both languages.
    ///   EYECANSEE_MTP=<serial> cargo test --release mtp_long_name_live -- --ignored --nocapture
    #[test]
    #[ignore = "needs the phone, EYECANSEE_MTP=<serial>"]
    fn mtp_long_name_live() {
        let serial = std::env::var("EYECANSEE_MTP").expect("EYECANSEE_MTP not set");
        let rt = tokio::runtime::Runtime::new().unwrap();
        let op = Store::Mtp(Arc::new(crate::mtp::Phone::new(&serial)));
        let root = rt.block_on(op.list("")).unwrap();
        let dir = format!("{}EyeCanSee-long-name-test/", root.dirs[0]);
        rt.block_on(op.create_dir(&dir)).unwrap();
        let name = format!("{}.jpg", "n".repeat(251)); // 255 characters, the most NTFS and ext4 allow
        let t = std::time::Instant::now();
        let r = rt.block_on(write_whole(&op, &format!("{dir}{name}"), encode(&picture(640, 480), image::ImageFormat::Jpeg)));
        println!("upload of a {}-character name: {r:?} in {:.2} s", name.chars().count(), t.elapsed().as_secs_f32());
        let left = rt.block_on(op.names(&dir));
        rt.block_on(op.delete(&dir, Deletion::Permanent)).unwrap();
        let left = left.unwrap();
        let (id, detail) = r.expect_err("a 255-character name must be refused");
        for lang in ["en", "it"] {
            println!("{lang}: {}", crate::i18n::I18n::detect(Some(lang)).t_args(id, &[("detail", &detail)]));
        }
        assert_eq!(id, "error-name-too-long");
        assert!(left.is_empty(), "nothing must be created: {left:?}");
    }

    /// As in the app on Windows on 2026-10-28: ten WebP files written to a folder of the phone
    /// (Convert and resize), then deleted one by one. The sixth delete hung for about five minutes
    /// (WPD), with every later call waiting behind it. Times of every call, to find the trigger.
    ///   EYECANSEE_MTP=<serial> cargo test --release mtp_ten_deletes_live -- --ignored --nocapture
    #[test]
    #[ignore = "needs the phone, EYECANSEE_MTP=<serial>"]
    fn mtp_ten_deletes_live() {
        let serial = std::env::var("EYECANSEE_MTP").expect("EYECANSEE_MTP not set");
        let rt = tokio::runtime::Runtime::new().unwrap();
        let op = Store::Mtp(Arc::new(crate::mtp::Phone::new(&serial)));
        let root = rt.block_on(op.list("")).unwrap();
        let dir = format!("{}EyeCanSee-deletes-test/", root.dirs[0]);
        println!("mtp_ten_deletes_live: {dir}");
        let webp = encode(&picture(800, 600), image::ImageFormat::WebP);
        let list = |d: &str| rt.block_on(op.list(d)).map(|_| ());
        let delete = |path: &str| rt.block_on(op.delete(path, Deletion::Permanent));
        let made = |dir: &str, n: usize| -> Result<(), source::Error> {
            rt.block_on(op.create_dir(dir))?;
            (0..n).try_for_each(|i| rt.block_on(write_whole(&op, &format!("{dir}w{i}.webp"), webp.clone())))
        };
        let first = || -> Result<(), String> {
            timed("files made", || made(&dir, 10))?;
            timed("list dir", || list(&dir))?;
            for i in 0..10 {
                timed(&format!("delete w{i}.webp"), || delete(&format!("{dir}w{i}.webp")))?;
            }
            timed("list dir after", || list(&dir))
        };
        // Each folder goes also after an error, which is said once it is gone.
        let outcome = first();
        let cleaned = timed("delete dir", || delete(&dir));
        outcome.and(cleaned).unwrap();
        // Under DCIM (indexed by Android), and each file read just before it is deleted, as the
        // thumbnails and the metadata panel do in the app.
        // EYECANSEE_MTP_DIR=<folder under the storage, with the final "/">: where the second part
        // runs (default DCIM/), e.g. an album a backup app watches.
        let under = std::env::var("EYECANSEE_MTP_DIR").unwrap_or_else(|_| "DCIM/".to_string());
        let dcim = format!("{}{under}EyeCanSee-deletes-test/", root.dirs[0]);
        println!("second part in {dcim}");
        let second = || -> Result<(), String> {
            timed("dcim files made", || made(&dcim, 6))?;
            timed("list dcim dir", || list(&dcim))?;
            // EYECANSEE_DELETE_WAIT=<seconds>: time for the phone's gallery to notice the new files
            // (in the app they were deleted 2-3 minutes after being written).
            if let Some(secs) = std::env::var("EYECANSEE_DELETE_WAIT").ok().and_then(|v| v.parse::<u64>().ok()) {
                println!("waiting {secs} s before deleting");
                std::thread::sleep(std::time::Duration::from_secs(secs));
            }
            for i in 0..6 {
                let path = format!("{dcim}w{i}.webp");
                if i % 2 == 0 {
                    timed(&format!("read w{i}.webp"), || rt.block_on(op.read(&path)).map(|_| ()))?;
                } else {
                    timed(&format!("read_range w{i}.webp"), || rt.block_on(op.read_range(&path, 0, 4096)).map(|_| ()))?;
                }
                timed(&format!("delete w{i}.webp"), || delete(&path))?;
            }
            timed("list dcim dir after", || list(&dcim))
        };
        let outcome = second();
        let cleaned = timed("delete dcim dir", || delete(&dcim));
        outcome.and(cleaned).unwrap();
    }

    /// On a real phone, not mounted by the desktop and with EyeCanSee closed: a test photo in a
    /// folder of its own, turned twice (the originals in its trash folder as "a.jpg" and
    /// "a (2).jpg"), the first one restored; then everything it made is deleted.
    #[test]
    #[ignore = "needs the phone, EYECANSEE_MTP=<serial>"]
    fn mtp_save_live() {
        let serial = std::env::var("EYECANSEE_MTP").expect("EYECANSEE_MTP not set");
        let rt = tokio::runtime::Runtime::new().unwrap();
        let op = Store::Mtp(Arc::new(crate::mtp::Phone::new(&serial)));
        let root = rt.block_on(op.list("")).unwrap();
        let dir = format!("{}EyeCanSee-save-test/", root.dirs[0]);
        let trash = format!("{dir}{TRASH_DIR}/");
        println!("mtp_save_live: {dir}");
        let original = encode(&picture(1024, 768), image::ImageFormat::Jpeg);
        let r = rt.block_on(async {
            op.create_dir(&dir).await?;
            write_whole(&op, &format!("{dir}a.jpg"), original.clone()).await?;
            Ok::<_, source::Error>(())
        });
        let run = || -> Result<(), String> {
            r.clone().map_err(|e| format!("{e:?}"))?;
            let path = format!("{dir}a.jpg");
            let names = |d: &str| rt.block_on(op.names(d)).unwrap();
            for expected in [vec!["a.jpg"], vec!["a (2).jpg", "a.jpg"]] {
                save(&rt, &op, &path, Turn::default().then(Op::Cw), Deletion::TrashFolder).map_err(|e| format!("save: {e:?}"))?;
                let mut in_trash: Vec<String> = names(&trash).into_iter().collect();
                in_trash.sort();
                if in_trash != expected {
                    return Err(format!("trash {in_trash:?}, expected {expected:?}"));
                }
                if names(&dir).iter().any(|n| n.contains(".eyecansee-")) {
                    return Err(format!("hidden files left in {:?}", names(&dir)));
                }
            }
            let back = rt.block_on(op.restore(&format!("{trash}a.jpg"), source::Conflict::KeepBoth)).map_err(|e| format!("restore: {e:?}"))?;
            if rt.block_on(op.read(&back)).map_err(|e| format!("{e:?}"))? != original {
                return Err(format!("{back} differs from the original"));
            }
            Ok(())
        };
        let outcome = run();
        let cleaned = rt.block_on(op.delete(&dir, Deletion::Permanent));
        outcome.unwrap();
        cleaned.unwrap();
    }

    /// The check before deleting folders: only their first level, a visible name before a hidden
    /// one, nothing found when the only odd file is in a subfolder; stopped on request.
    #[test]
    fn first_unseen_in_folders() {
        #[cfg(unix)]
        crate::test_skip::as_a_user();
        let dir = std::env::temp_dir().join(format!("eyecansee-unseen-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for path in ["Photos/a.jpg", "Photos/sub/notes.txt", "Docs/b.jpg", "Docs/.hidden", "Docs/contract.pdf", "Docs/sub/c.jpg", "Hidden/.git/config"] {
            let f = dir.join(path);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, b"x").unwrap();
        }
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(dir.to_str().unwrap())).unwrap());
        let rt = tokio::runtime::Runtime::new().unwrap();
        use std::sync::atomic::AtomicBool;
        let go = AtomicBool::new(false);
        let check = |dirs: &[&str], stop: &AtomicBool| rt.block_on(first_unseen(&op, &dirs.iter().map(|d| d.to_string()).collect::<Vec<_>>(), stop));
        assert_eq!(check(&["Photos/"], &go).unwrap(), None, "notes.txt is in a subfolder, not looked at");
        // A PDF is in the grid in a build with the `pdf` feature (#396): then only the hidden file.
        let unseen = if cfg!(feature = "pdf") { ".hidden" } else { "contract.pdf" };
        assert_eq!(check(&["Photos/", "Docs/"], &go).unwrap(), Some((unseen.into(), "Docs/".into())));
        assert_eq!(check(&["Hidden/"], &go).unwrap(), Some((".git".into(), "Hidden/".into())));
        assert_eq!(check(&["Docs/"], &AtomicBool::new(true)).unwrap_err().0, "error-cancelled");
        #[cfg(unix)]
        {
            // A folder that cannot be read: an error, for the careful warning.
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(dir.join("Docs"), std::fs::Permissions::from_mode(0o000)).unwrap();
            let r = check(&["Docs/"], &go);
            std::fs::set_permissions(dir.join("Docs"), std::fs::Permissions::from_mode(0o755)).unwrap();
            assert!(r.is_err(), "{r:?}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A loader on a new folder of this run with an image `a.png`, and what it sends.
    fn loader_on(rt: &tokio::runtime::Runtime, name: &str) -> (Loader, std::sync::mpsc::Receiver<Msg>, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("eyecansee-generations-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        image::DynamicImage::new_rgb8(8, 6).save(dir.join("a.png")).unwrap();
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let (tx, rx) = std::sync::mpsc::channel();
        (Loader::new(rt.handle().clone(), op, format!("{}/", dir.display()), tx, egui::Context::default()), rx, dir)
    }

    /// Audit 1.9: the files of the thumbnail queue are copied once for a generation, again after
    /// a file renamed in place (`forget_thumb_files`) and for a new generation.
    #[test]
    fn thumb_queue_files_copied_once_a_generation() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let (loader, _rx, dir) = loader_on(&rt, "queue-files");
        let copies = std::cell::Cell::new(0);
        let files = || {
            copies.set(copies.get() + 1);
            vec![File { path: "a.png".into(), size: 1, modified: String::new() }]
        };
        // No position queued: nothing read, the workers stay idle.
        let generation = loader.next_generation();
        loader.set_thumb_queue(generation, Vec::new(), files);
        loader.set_thumb_queue(generation, Vec::new(), files);
        assert_eq!(copies.get(), 1, "copied again for the same generation");
        loader.forget_thumb_files();
        loader.set_thumb_queue(generation, Vec::new(), files);
        assert_eq!(copies.get(), 2, "not copied again after a rename");
        loader.set_thumb_queue(loader.next_generation(), Vec::new(), files);
        assert_eq!(copies.get(), 3, "not copied for a new generation");
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Audit 1.2: the generation of a new loader (another source opened) is never one of the
    /// loader before: its late results were taken for those of the folder open, by position.
    #[test]
    fn generations_of_two_loaders_differ() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let (old, _rx, a) = loader_on(&rt, "two-old");
        let before = old.next_generation();
        let (new, _rx, b) = loader_on(&rt, "two-new");
        let now = new.next_generation();
        assert_ne!(before, now, "the new source's results could not be told from the old one's");
        assert!(now > before);
        for d in [a, b] {
            std::fs::remove_dir_all(d).unwrap();
        }
    }

    /// Audit 2.6, scenario 2 (#282): a thumbnail asked to the old loader after three changes of
    /// folder there, and three changes of folder in the loader of the source opened after it: no
    /// generation of the new one is one of the old one, so a late `Loaded` of the old one never
    /// lands in a cell of the new folder with the same index.
    #[test]
    fn three_changes_of_folder_in_each_loader() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let (old, _rx, a) = loader_on(&rt, "three-old");
        let before: Vec<u64> = (0..3).map(|_| old.next_generation()).collect();
        let (new, _rx, b) = loader_on(&rt, "three-new");
        let now: Vec<u64> = (0..3).map(|_| new.next_generation()).collect();
        for d in [a, b] {
            std::fs::remove_dir_all(d).unwrap();
        }
        assert!(now.iter().all(|g| !before.contains(g)), "old {before:?}, new {now:?}");
    }

    /// Audit 1.2 and 2.6 (choice D1): an image of the viewer asked to the loader before, still
    /// waiting for its turn, is not read once another source is open; it came in the folder open
    /// under the index it was asked with.
    #[test]
    fn queued_image_of_the_old_loader_not_read() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let (old, rx, a) = loader_on(&rt, "queued");
        // The loader's own, and the one of the permits held here.
        let idle = Arc::strong_count(&old.full);
        let held = old.full.clone().try_acquire_many_owned(2).unwrap();
        let generation = old.next_generation();
        old.load_full(generation, 0, "a.png".into(), None, crate::view_memory::Wanted::Shown);
        let wait = crate::test_wait::Wait::new();
        while Arc::strong_count(&old.full) == idle + 1 {
            wait.check(|| "the request's start".into());
            std::thread::yield_now();
        }
        let (new, _rx, b) = loader_on(&rt, "queued-new");
        new.next_generation();
        drop(held);
        while Arc::strong_count(&old.full) > idle {
            wait.check(|| "the request's end".into());
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let read: Vec<usize> = rx.try_iter().filter_map(|m| match m {
            Msg::Loaded { index, .. } => Some(index),
            _ => None,
        }).collect();
        assert!(read.is_empty(), "the old loader read its image after the new source opened: {read:?}");
        for d in [a, b] {
            std::fs::remove_dir_all(d).unwrap();
        }
    }

    /// Audit of 9/12 (Windows log): a slow video waiting for a SLOW place held by someone else
    /// (another loader, the viewer) was made only when the grid rewrote the queue: no worker was
    /// woken when the place was given back, and the video waited forever. Here both places are
    /// held while the video arrives, then given back: its thumbnail comes (made or not, with or
    /// without libmpv).
    #[test]
    fn a_slow_video_is_made_when_a_place_frees() {
        let _one = crate::video_read::SLOW_TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let rt = tokio::runtime::Runtime::new().unwrap();
        let dal = opendal::Operator::new(opendal::services::Memory::default()).unwrap();
        rt.block_on(dal.write("a.mp4", vec![0u8; 4096])).unwrap();
        let op = Store::Dal(dal);
        let held = rt.block_on(SLOW.acquire_many(2)).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let loader = Loader::new(rt.handle().clone(), op, "memory-slow-place/".into(), tx, egui::Context::default());
        let generation = loader.next_generation();
        loader.set_thumb_queue(generation, vec![0], || vec![File { path: "a.mp4".into(), size: 4096, modified: String::new() }]);
        // Every worker with nothing to do but wait: the video does not come by itself.
        crate::test_wait::Wait::new().until("the video waiting for its turn", || {
            let q = loader.queue.lock().unwrap();
            q.slow.len() == 1 && q.at_rest()
        });
        drop(held);
        let (given, wait) = (std::time::Instant::now(), crate::test_wait::Wait::new());
        let mut loaded = None;
        while loaded.is_none() && !wait.over() {
            if let Ok(Msg::Loaded { index: 0, thumb: true, image, .. }) = rx.recv_timeout(std::time::Duration::from_millis(100)) {
                loaded = Some(image.map(|_| "made"));
            }
        }
        assert!(loaded.is_some(), "no thumbnail {:?} after the places were given back", given.elapsed());
        println!("thumbnail {loaded:?}, {:.2} s after the places were given back", given.elapsed().as_secs_f64());
    }

    /// Shift + F5 on a slow disk: the grid reads the old thumbnail from the cache before the cache's
    /// writer takes it away, and it comes after the message that it is gone (`Msg::Forgotten`), both
    /// before the next frame. It stayed on the screen, and was not made again. The old one is 5x5,
    /// the one made from the file 8x6.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_thumbnail_read_before_it_was_forgotten_does_not_stay() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("loader::tests::a_thumbnail_read_before_it_was_forgotten_does_not_stay") {
            return;
        }
        let shown = |a: &crate::App| a.thumbs.get(&0).map(|t| t.as_ref().map(|t| t.texture_at(1.0).resolution()).map_err(|e| e.to_string()));
        let at_rest = |a: &crate::App| a.loader.as_ref().unwrap().queue.lock().unwrap().at_rest();
        let mut h = Harness::new(&folder("late-old-thumbnail", &["a.png"]));
        h.until(|a| shown(a).is_some() && thumbcache::stats().0 == 1, "the thumbnail shown and in the cache");
        assert_eq!(shown(&h.app), Some(Ok([8, 6])));
        thumbcache::save(&h.app.base, &h.app.files()[0].clone(), &image::DynamicImage::new_rgb8(5, 5));
        let held = thumbcache::Held::new();
        let ((read, old_read), (go, wait)) = (std::sync::mpsc::channel(), std::sync::mpsc::channel::<()>());
        *crate::thumb_queue::tests::AFTER_READ.lock().unwrap() = Some(Box::new(move || {
            let _ = read.send(());
            let _ = wait.recv();
        }));
        let ctx = h.ctx.clone();
        h.app.redo_all_thumbs(&ctx);
        h.until(|_| old_read.try_recv().is_ok(), "the old thumbnail read from the cache");
        // Taken away and said, then the old one goes on; no frame until everything is sent.
        drop(held);
        assert!(thumbcache::written(crate::test_wait::limit(crate::test_wait::SECS)), "the cache's writer done");
        assert_eq!(thumbcache::stats().0, 0, "the old thumbnail still in the cache");
        drop(go);
        crate::test_wait::Wait::new().until("the thumbnail sent", || at_rest(&h.app));
        h.until(|a| shown(a).is_some() && at_rest(a), "a thumbnail shown, no other asked");
        assert_eq!(shown(&h.app), Some(Ok([8, 6])), "the old thumbnail stayed");
    }

    /// The viewer asks for a SLOW place while a folder's slow videos wait for one: it is not put
    /// behind all of them. One worker of the folder waits for a place, the others for a new
    /// queue; the viewer gets the next place but one.
    #[test]
    fn the_viewer_is_not_behind_every_slow_video() {
        let _one = crate::video_read::SLOW_TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let rt = tokio::runtime::Runtime::new().unwrap();
        let dal = opendal::Operator::new(opendal::services::Memory::default()).unwrap();
        let videos: Vec<File> = (0..8).map(|i| File { path: format!("{i}.mp4"), size: 4096, modified: String::new() }).collect();
        for v in &videos {
            rt.block_on(dal.write(&v.path, vec![0u8; 4096])).unwrap();
        }
        let held = rt.block_on(SLOW.acquire_many(2)).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let loader = Loader::new(rt.handle().clone(), Store::Dal(dal), "memory-viewer-place/".into(), tx, egui::Context::default());
        let generation = loader.next_generation();
        loader.set_thumb_queue(generation, (0..8).collect(), || videos.clone());
        // Every worker with nothing to do but wait, those for a SLOW place already in its line.
        crate::test_wait::Wait::new().until("the videos waiting for their turn", || {
            let q = loader.queue.lock().unwrap();
            q.slow.len() == 8 && q.at_rest()
        });
        // The viewer's request polled here, not by a task of the runtime: in SLOW's line before the
        // held places come back, and given one, or not, at that moment. With a task, the count was
        // read after it woke up, and in the whole suite on Windows (no video engine in the tests:
        // each video fails at once) the worker's one place had made all 8 by then (Windows 11, 9/12).
        let mut viewer = std::pin::pin!(SLOW.acquire());
        let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
        assert!(viewer.as_mut().poll(&mut cx).is_pending(), "a SLOW place free while both were held");
        drop(held);
        let std::task::Poll::Ready(place) = viewer.as_mut().poll(&mut cx) else {
            let made = rx.try_iter().filter(|m| matches!(m, Msg::Loaded { thumb: true, .. })).count();
            panic!("no place for the viewer when the two held came back ({made} of 8 slow videos made)");
        };
        drop(place.unwrap());
    }

    /// MIN (16/12): the details are read once the cache's writer has written what it was sent
    /// before; held, as on a slow disk, the window's thread does not wait for it (`load_infos`
    /// waits on another one) and the details are answered after `WRITTEN_WITHIN` at most. In its
    /// own process: the writer is held for that long, and it is the writer of every test of the
    /// process.
    #[test]
    fn details_asked_while_the_cache_is_held_do_not_wait_for_it() {
        if crate::audit_family_1::own_folder("loader::tests::details_asked_while_the_cache_is_held_do_not_wait_for_it") {
            return;
        }
        let rt = tokio::runtime::Runtime::new().unwrap();
        let (loader, rx, dir) = loader_on(&rt, "held-cache");
        let held = crate::thumbcache::Held::new();
        let size = std::fs::metadata(dir.join("a.png")).unwrap().len();
        let waits = crate::thumbcache::WAITS.get();
        loader.load_infos(loader.next_generation(), vec![File { path: "a.png".into(), size, modified: String::new() }], crate::thumb_details::Read::Whole);
        let waited = crate::thumbcache::WAITS.get() - waits;
        // The answer comes while the cache is still held: not at the end of a wait for it.
        let limit = WRITTEN_WITHIN + crate::test_wait::limit(60);
        let answered = std::iter::from_fn(|| rx.recv_timeout(limit).ok()).any(|m| matches!(m, Msg::Info { .. }));
        drop(held);
        std::fs::remove_dir_all(dir).unwrap();
        assert_eq!(waited, 0, "the window waited for the cache");
        assert!(answered, "no answer while the cache was held");
    }
}
