//! The editor opened: on which image Edit image… and Rotate and crop… act (or why not), the page
//! opened on it or on a new image, and the document started once the image is read.

use std::collections::HashSet;
use std::sync::Arc;

use eframe::egui;

use super::{Place, Tool, Window};
use crate::App;
use crate::edit::animated::{self as anim, HEAD};
use crate::edit::doc::Doc;
use crate::edit::history::History;
use crate::encode::{Format, Original};
use crate::rotate::Crop;
use crate::transform::Turn;

/// The pictures found animated or with several pages (the editor is off for the animated, Save
/// as… says it saves only the picture shown), and those already looked at (`probe_animated`).
#[derive(Default)]
pub(crate) struct Animated {
    found: HashSet<String>,
    /// Place and path: a file is read once.
    probed: HashSet<String>,
}

impl Animated {
    pub(crate) fn insert(&mut self, path: String) -> bool {
        self.found.insert(path)
    }

    pub(crate) fn contains(&self, path: &str) -> bool {
        self.found.contains(path)
    }

    /// The file `path`, read, has one picture; it is not looked at again for that (`probe_animated`).
    pub(crate) fn one_picture(&mut self, path: &str) {
        self.found.remove(path);
    }

    /// The file `path` of the place `base` was written again: looked at anew.
    pub(crate) fn forget(&mut self, base: &str, path: &str) {
        self.found.remove(path);
        self.probed.remove(&format!("{base}{path}"));
    }
}

/// Read whole, to tell what its start does not, when on this computer and no larger than this.
const WHOLE_LOCAL: u64 = 64 << 20;

impl App {
    /// The image Edit image… and Rotate and crop… would open: one picture (in the viewer the one
    /// shown); `None` too for one the viewer found animated.
    pub(crate) fn edit_target(&self, path: Option<String>) -> Option<String> {
        let picture = if self.viewing.is_some() {
            self.viewing_photo().then(|| self.target()).flatten()
        } else {
            let images = self.grid_images(path);
            if images.len() == 1 { images.into_iter().next() } else { None }
        };
        picture.filter(|p| !self.edit_refused(p))
    }

    pub(crate) fn can_edit(&self, path: Option<String>) -> bool {
        self.edit_target(path).is_some()
    }

    /// Why the editor is off for the item (`greyed::editor_id`): no picture (a video, an audio file,
    /// a 3D model, a CAD drawing), several, or one found animated.
    pub(crate) fn edit_off(&self, path: Option<String>) -> Option<String> {
        if let Some(why) = self.sound_only_off() {
            return Some(why);
        }
        let files = match path {
            None => self.files_chosen_now(),
            path => std::rc::Rc::new(self.files_chosen(path)),
        };
        let pictures: Vec<&String> = files.iter().filter(|p| crate::decode::is_image(p)).collect();
        // A video that turns here is told so; an AVI only that the editor is for pictures.
        let video = files.iter().any(|p| crate::decode::is_video(p) && crate::video_turn::holds_rotation(p));
        let animated = matches!(pictures.as_slice(), [p] if self.edit_refused(p));
        crate::greyed::editor_id(files.len(), pictures.len(), video, animated).map(|id| self.i18n.t(id))
    }

    /// In the grid, the one picture chosen is looked at before the editor is asked for: animated,
    /// Edit image… is off there too, as in the viewer, which reads it whole.
    pub(crate) fn probe_chosen(&mut self, ctx: &egui::Context) {
        if self.viewing.is_some() || self.editor.is_some() || self.convert.is_some() {
            return;
        }
        if let [path] = self.grid_images(None).as_slice() {
            self.probe_animated(ctx, path);
        }
    }

    /// Reads the start of `path`, without decoding it, to know whether it is animated or has
    /// several pages (`animated`, through `Msg::Animated`). When the start does not tell, the
    /// whole file, on this computer up to `WHOLE_LOCAL`. Once per file.
    fn probe_animated(&mut self, ctx: &egui::Context, path: &str) {
        if !anim::may_be(path) || self.animated.contains(path) || !self.animated.probed.insert(format!("{}{path}", self.base)) {
            return;
        }
        let Some(loader) = &self.loader else { return };
        let store = loader.store();
        // The size from the listing: a file shorter than `HEAD` is read whole at once.
        let size = self.listings.get(&crate::source::parent(path)).and_then(|l| l.as_ref().ok()).and_then(|l| l.files.iter().find(|f| f.path == path)).map(|f| f.size);
        let whole = !crate::kept::remote(&store) && size.is_some_and(|s| s <= WHOLE_LOCAL);
        let (tx, ctx, path) = (self.tx.clone(), ctx.clone(), path.to_string());
        self.rt.spawn(async move {
            let (found, pages) = found_animated(&store, &path, size, whole).await;
            if let Some(pages) = pages {
                let _ = tx.send(crate::loader::Msg::Paged(path.clone(), pages));
            }
            if found && tx.send(crate::loader::Msg::Animated(path)).is_ok() {
                ctx.request_repaint();
            }
        });
    }

    /// Edit image… (`Tool::Select`) or Rotate and crop… (`Tool::Crop`) on one image.
    pub(crate) fn open_editor(&mut self, path: Option<String>, tool: Tool) {
        // In the grid the one picture among the files chosen (a video next to it is left out).
        let picture = if self.viewing.is_some() { None } else { self.grid_images(path.clone()).into_iter().next() };
        let Some(path) = picture.or(path).or_else(|| self.target()).filter(|p| crate::decode::is_image(p)) else { return };
        if self.edit_refused(&path) {
            return;
        }
        let Some(loader) = &self.loader else { return };
        // From the viewer: as it is shown there.
        let turn = if self.viewing.is_some() { self.turn } else { Turn::default() };
        let mut w = Window::new(path.clone(), turn, tool);
        fonts_aside();
        let store = loader.store();
        w.remote = crate::kept::remote(&store).then_some(if matches!(store, crate::source::Store::Mtp(_)) { "edit-remote-phone" } else { "edit-remote-server" });
        // Every save goes where the image is, whatever the grid opens meanwhile.
        w.place = Some(Place { store, base: self.base.clone() });
        // Fractions of the long side until the image is read (`editor_original`).
        w.styles = self.settings.edit_styles.clone();
        w.taken = self.settings.edit_colours.clone();
        w.waits = true;
        self.editor_waits(&mut w);
        self.editor = Some(w);
    }

    /// The picture of the editor just opened asked for: at once, but of a TIFF being written once it
    /// is, as its pages may change place (Remove pages…, #439); then with the page and the turn the
    /// viewer has by then.
    pub(super) fn editor_waits(&mut self, w: &mut Window) {
        let Some(loader) = self.loader.as_ref().filter(|_| w.waits) else { return };
        let tiff = self.page_count(&w.path).is_some() || Format::of_file(self.real_name(&w.path)) == Some(Format::Tiff);
        if tiff && w.place.as_ref().is_some_and(|p| self.saving.has(&p.base, &w.path)) {
            return;
        }
        w.waits = false;
        if self.viewing.is_some() {
            // The page shown there; from the grid the first.
            (w.at, w.start_turn) = (self.page_on_screen(&w.path), self.turn);
        }
        loader.load_original(w.asked, w.path.clone(), self.listed(&w.path), true, Some(w.at), false);
    }

    /// File > New image…: the empty image in the editor, named in the folder open; Save as…
    /// writes it.
    pub(crate) fn open_new_image(&mut self, ctx: &egui::Context, image: image::DynamicImage, name: &str) {
        let Some(loader) = &self.loader else { return };
        fonts_aside();
        let mut w = Window::new(format!("{}{name}.png", self.dir), Turn::default(), Tool::Select);
        w.place = Some(Place { store: loader.store(), base: self.base.clone() });
        w.new = true;
        w.styles = self.settings.edit_styles.clone();
        w.taken = self.settings.edit_colours.clone();
        self.editor = Some(w);
        let original = Arc::new(Original::with_meta(image, &[]));
        let preview = crate::mipmap::Halved::of(crate::decode::preview(&original.image));
        self.editor_original(ctx, Ok((original, preview, 0)));
    }

    /// The file of the picture being opened, for its saves (`Msg::EditRead`).
    pub(crate) fn on_edit_read(&mut self, asked: u64, bytes: Arc<Vec<u8>>, seen: crate::replace::seen::Seen) {
        if let Some(w) = self.editor.as_mut().filter(|w| w.asked == asked) {
            (w.bytes, w.opened) = (Some(bytes), Some(seen));
        }
    }

    pub(crate) fn editor_original(&mut self, ctx: &egui::Context, r: Result<(Arc<Original>, crate::mipmap::Halved, u64), String>) {
        let Some(w) = &mut self.editor else { return };
        // Sent before its picture (`Msg::RealName`).
        let real = self.real_names.get(&w.path).filter(|_| !w.new).map_or(w.format, |real| crate::encode::Format::of_file(real));
        if real != w.format {
            (w.format, w.transparent) = (real, real != Some(crate::encode::Format::Jpeg));
        }
        // Opened before it was known: off from now on.
        if r.as_ref().is_err_and(|e| e == super::ANIMATED) {
            self.animated.insert(w.path.clone());
        }
        // The photo as read; at the document's size from the next frame (`follow_size`).
        w.full = r.as_ref().ok().map(|(original, ..)| original.clone());
        w.scaled = None;
        w.original = Some(r.map(|(original, preview, size)| (original, crate::mipmap::Picture::halved(ctx, "edit-original", preview), size)));
        // Nor from an error: the memory asked about first (`view_memory`), the image comes after.
        if w.history.is_some() || !matches!(w.original, Some(Ok(_))) {
            return;
        }
        // The document starts from the image as the viewer showed it.
        let (iw, ih) = w.upright();
        let mut doc = Doc::new(iw, ih, (!w.transparent).then(|| [w.color.r(), w.color.g(), w.color.b()]));
        doc.turn = w.start_turn;
        if doc.turn.sideways() {
            doc.crop = Crop::centred(ih as f32, iw as f32);
        }
        w.doc = doc;
        w.refit();
        w.history = Some(History::new(w.doc.clone()));
        // The widths remembered are fractions of the long side: in pixels of this image now.
        let long = w.long();
        for (_, s) in &mut w.styles {
            s.width = (s.width * long).max(1.0);
            s.letters *= long;
        }
    }
}

/// Whether the picture `path` (`size` bytes, if known) is animated or has several pages: told by
/// its start, or by the whole file when short, or with `whole`; `false` when not known. With it how
/// many pages it has, when it is a TIFF and they can be counted: read whole, or on this computer.
async fn found_animated(store: &crate::source::Store, path: &str, size: Option<u64>, whole: bool) -> (bool, Option<usize>) {
    let short = read_whole(size);
    let head = if short { store.read(path).await } else { start(store, path).await };
    let Ok(head) = head else { return (false, None) };
    // Of a size not known, and its start was all of it.
    let short = short || (head.len() as u64) < HEAD;
    let told = if short { None } else { anim::from_head(&head, &crate::inside::real_name(&head, path)) };
    let (found, pages) = match told {
        Some(true) => (true, pages_on_disk(store, path, &head).await),
        Some(false) => (false, None),
        None if short || whole => {
            let bytes = if short { head } else { store.read(path).await.unwrap_or_default() };
            let name = path.to_string();
            tokio::task::spawn_blocking(move || (!bytes.is_empty() && crate::edit::save::animated(&bytes, &name), crate::tiff_file::count(&bytes, &name))).await.unwrap_or_default()
        }
        None => (false, None),
    };
    log!("animated {path:?}: {found} ({})", if told.is_some() { "from its start" } else { "read whole" });
    (found, pages)
}

/// Whether a file of `size` bytes is read whole at once, not only its start: only one known to be
/// short, not of a size unknown, or that a server gives as 0.
fn read_whole(size: Option<u64>) -> bool {
    size.is_some_and(|s| (1..=HEAD).contains(&s))
}

/// The first `HEAD` bytes of the file `path`, all of it when it is shorter. Where a read past the
/// end is an error (`inside::head`) its size is asked, and never more than `HEAD` bytes are read:
/// a server that gives 0 for a size it does not know gets no read of the whole file.
async fn start(store: &crate::source::Store, path: &str) -> Result<Vec<u8>, crate::source::Error> {
    match store.read_range(path, 0, HEAD).await {
        Err(e) => match store.size(path).await {
            Ok(size) if (1..HEAD).contains(&size) => store.read_range(path, 0, size).await,
            _ => Err(e),
        },
        head => head,
    }
}

/// How many pages the file `path`, which starts with `head`, has, when it is a TIFF on this
/// computer: only its directories are read.
async fn pages_on_disk(store: &crate::source::Store, path: &str, head: &[u8]) -> Option<usize> {
    let tiff = crate::encode::Format::of_file(&crate::inside::real_name(head, path)) == Some(crate::encode::Format::Tiff);
    let local = crate::occt::local(store, path).filter(|_| tiff)?;
    let count = move || crate::tiff_file::pages(&mut std::io::BufReader::new(std::fs::File::open(local).ok()?)).ok().map(|p| p.list.len());
    tokio::task::spawn_blocking(count).await.ok().flatten()
}

/// The fonts of the texts and bubbles loaded in a thread as the page opens, while its picture
/// is read: the first frame that draws letters waited for every font of the system (audit 5.14).
fn fonts_aside() {
    if !crate::decode::fonts_loaded() {
        crate::logging::spawn_named("edit-fonts", || drop(crate::decode::usvg_options()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file is read whole at once only when it is known to be short: of an unknown size, or one a
    /// server gives as 0, only its start (a file of gigabytes was read whole).
    #[test]
    fn only_a_short_file_is_read_whole() {
        assert!(read_whole(Some(1)) && read_whole(Some(HEAD)));
        for size in [None, Some(0), Some(HEAD + 1)] {
            assert!(!read_whole(size), "{size:?}");
        }
    }

    /// A picture that could not be read at first (the memory asked about), then read: the document
    /// starts from the picture, with its size and its widths, not from the error's 1 × 1.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_document_starts_from_the_picture_read() {
        use crate::audit_family_1::{Harness, own_folder};
        if own_folder("edit_page::open::tests::the_document_starts_from_the_picture_read") {
            return;
        }
        let mut h = Harness::new(&super::super::defects::white("read-after-error"));
        let mut w = Window::new("p/a.png".into(), Turn::default(), Tool::Select);
        w.styles = vec![(crate::edit::geom::Kind::Rect, crate::edit::doc::Style { width: 0.25, ..Default::default() })];
        h.app.editor = Some(w);
        let ctx = h.ctx.clone();
        h.app.editor_original(&ctx, Err(crate::view_memory::error(1 << 40)));
        let image = image::DynamicImage::new_rgb8(64, 48);
        let preview = crate::mipmap::Halved::of(crate::decode::preview(&image));
        h.app.editor_original(&ctx, Ok((Arc::new(Original::with_meta(image, &[])), preview, 0)));
        let w = h.app.editor.as_ref().unwrap();
        assert_eq!((w.doc.crop.w, w.doc.crop.h, w.styles[0].1.width), (64.0, 48.0, 16.0));
        assert_eq!(w.history.as_ref().map(|h| h.doc() == &w.doc), Some(true));
    }

    /// Edit image… off from the grid too: an animated or multi-page file is found from its start,
    /// a large one whose start does not tell only when it may be read whole; a still one never.
    #[test]
    fn found_from_the_start_or_whole() {
        let dir = std::env::temp_dir().join(format!("eyecansee-probe-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let small = image::DynamicImage::new_rgb8(8, 8);
        let mut png = Vec::new();
        small.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        // Two pages of noise: the directories come after more than `HEAD` bytes of pixels.
        let big = image::DynamicImage::ImageRgb8(image::RgbImage::from_fn(400, 400, |x, y| image::Rgb([(x * 7 + y) as u8, (y * 3) as u8, (x ^ y) as u8])));
        let files = [("still.png", png.clone()), ("moving.png", crate::encode::tests::apng(&png)), ("pages.tif", crate::encode::tests::tiff_pages(&big))];
        for (name, bytes) in &files {
            std::fs::write(dir.join(name), bytes).unwrap();
        }
        let store = crate::source::Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let rt = tokio::runtime::Runtime::new().unwrap();
        let size = |n: usize| Some(files[n].1.len() as u64);
        assert!(files[2].1.len() as u64 > HEAD && anim::from_head(&files[2].1[..HEAD as usize], "pages.tif").is_none());
        let found = |name: &str, size, whole| rt.block_on(found_animated(&store, name, size, whole));
        assert_eq!(found("still.png", size(0), false), (false, None));
        assert_eq!(found("moving.png", size(1), false), (true, None));
        assert_eq!(found("moving.png", None, false), (true, None));
        assert_eq!(found("pages.tif", size(2), false), (false, None));
        // Of a size not known: only its start is read, as of one known to be long.
        assert_eq!(found("pages.tif", None, false), (false, None));
        assert_eq!(found("pages.tif", size(2), true), (true, Some(2)), "with how many pages");
        assert_eq!(found("gone.png", None, true), (false, None));
        // The start tells that there are more, the directories on the disk how many.
        let first = image::DynamicImage::new_rgb8(8, 8);
        std::fs::write(dir.join("few.tif"), [crate::encode::tests::tiff_pages(&first), vec![0; HEAD as usize]].concat()).unwrap();
        assert_eq!(found("few.tif", Some(HEAD + 1000), false), (true, Some(2)));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
