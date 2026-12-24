//! The pages of a TIFF for the viewer (#439), however many they are: the file is kept as it is and
//! only the pages near the one shown are decoded, on a thread of their own, within a ceiling
//! (`CAP`). A page that cannot be read is an error in its own place. No egui here but its image type.

use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex};

use eframe::egui::ColorImage;

use crate::view_memory::{self, Use};

/// Most memory the pages decoded and held may take, with their halved copies: the one shown is
/// always held, those near it only within this.
const CAP: usize = super::MAX_BYTES;

/// How many pages on each side of the one shown are prepared.
const NEAR: usize = 2;

/// A page as the viewer shows it, with its halved copies (`mipmap`).
pub struct Page {
    pub image: Arc<ColorImage>,
    pub halves: Vec<Arc<ColorImage>>,
}

impl Page {
    fn bytes(&self) -> usize {
        std::iter::once(&self.image).chain(&self.halves).map(|i| i.pixels().len() * 4).sum()
    }
}

/// A page, or why it cannot be read (`view_memory::error` of one too large for the memory).
pub type Read = Result<Arc<Page>, String>;

pub struct Pages {
    base: String,
    name: String,
    /// Where the directory of each page is.
    offsets: Vec<u64>,
    /// The file is cut or damaged: more pages may have been in it (`tiff_file::Pages::cut`).
    pub cut: bool,
    /// What the file's own header points at.
    first: u64,
    /// The file, its header pointed at the page while it is decoded: one copy for all of them.
    file: Mutex<Vec<u8>>,
    /// Its length, asked by the window's thread: `file` is held as long as a page is decoded.
    size: usize,
    held: Mutex<Held>,
    cap: usize,
}

/// The pages decoded around the one shown.
#[derive(Default)]
struct Held {
    /// The page shown; `None` when the viewer shows another file.
    at: Option<usize>,
    pages: HashMap<usize, Read>,
    /// The bytes of the pages decoded once, also of those let go.
    sizes: HashMap<usize, usize>,
    /// A thread is decoding them (`Pages::start`).
    reading: bool,
}

impl Pages {
    /// The TIFF `bytes`, the file `name` of the source `base`; the bytes back when it has not two
    /// pages or more, or is a RAW photo.
    pub fn new(base: &str, name: &str, bytes: Vec<u8>) -> Result<Self, Vec<u8>> {
        if !crate::tiff_file::is_paged(&bytes, name) {
            return Err(bytes);
        }
        let Ok(found) = crate::tiff_file::pages(&mut std::io::Cursor::new(&bytes)) else { return Err(bytes) };
        let offsets = found.list.iter().map(|p| p.at).collect();
        Ok(Self { base: base.into(), name: name.into(), offsets, cut: found.cut, first: found.first, size: bytes.len(), file: Mutex::new(bytes), held: Mutex::default(), cap: CAP })
    }

    pub fn len(&self) -> usize {
        self.offsets.len()
    }

    /// The bytes of the file, held as long as this is.
    pub fn file_size(&self) -> usize {
        self.size
    }

    /// The page `n` decoded as the viewer decodes a TIFF (`decode::decode`). One too large for
    /// the memory is not, unless `anyway`: each page has its own size.
    pub fn decode(&self, n: usize, anyway: bool) -> Result<ColorImage, String> {
        self.at_page(n, anyway, crate::decode::decode)
    }

    /// The page `n` small, its long side at most `side`, for the window that chooses pages.
    pub fn thumb(&self, n: usize, side: u32) -> Result<ColorImage, String> {
        let small = self.at_page(n, false, |file, name| crate::decode::thumbnail(file, name, side))?;
        Ok(crate::decode::to_color_image(small))
    }

    /// What `read` makes of the file with its header at the page `n`.
    fn at_page<T>(&self, n: usize, anyway: bool, read: impl FnOnce(&[u8], &str) -> Result<T, String>) -> Result<T, String> {
        let offset = *self.offsets.get(n).ok_or_else(|| format!("no page {}", n + 1))?;
        let mut file = self.file.lock().unwrap();
        crate::tiff_file::point_at(&mut file, offset).ok_or("not a TIFF header")?;
        // A fault of a decoder on a damaged page is that page's error, the others go on.
        let made = catch_unwind(AssertUnwindSafe(|| {
            if !anyway && let Some(need) = too_large(&file, &self.name, Use::View) {
                return Err(view_memory::error(need));
            }
            read(&file, &self.name)
        }));
        let _ = crate::tiff_file::point_at(&mut file, self.first);
        made.unwrap_or_else(|payload| Err(crate::edit_page::fault_text(&*payload)))
    }

    /// `f` on the file as it is. Waits for the page being decoded: not on the window's thread.
    pub fn with_file<T>(&self, f: impl FnOnce(&[u8]) -> T) -> T {
        f(&self.file.lock().unwrap())
    }

    /// The page `n`, if it is held.
    pub fn get(&self, n: usize) -> Option<Read> {
        self.held.lock().unwrap().pages.get(&n).cloned()
    }

    /// The viewer shows the page `n`: those near it are the ones to read (`start`). One found too
    /// large for the memory and opened anyway since is read again.
    pub fn show(&self, n: usize) {
        let mut held = self.held.lock().unwrap();
        held.at = Some(n);
        if self.asks(held.pages.get(&n)) && view_memory::anyway(&self.base, &self.name, false) {
            held.pages.remove(&n);
        }
    }

    /// The pages that could not be read are read again: the additional formats have arrived.
    pub fn try_again(&self) {
        self.held.lock().unwrap().pages.retain(|_, p| p.is_ok());
    }

    fn asks(&self, page: Option<&Read>) -> bool {
        matches!(page, Some(Err(e)) if view_memory::need_of(e).is_some())
    }

    /// The viewer shows another file: the pages decoded are let go.
    pub fn rest(&self) {
        let mut held = self.held.lock().unwrap();
        held.at = None;
        held.pages.clear();
    }

    /// Whether a thread is to be started for `read_near`: a page is missing and none is at it.
    pub fn start(&self) -> bool {
        let mut held = self.held.lock().unwrap();
        let start = !held.reading && held.next(self.len(), self.cap).is_some();
        held.reading |= start;
        start
    }

    /// Reads the pages near the one shown, that one first, whichever it is meanwhile, until none
    /// is missing or `wanted` says no more; `came` after each. On a thread of its own, once
    /// `start` said so.
    pub fn read_near(&self, wanted: impl Fn() -> bool, came: impl Fn()) {
        loop {
            let next = {
                let mut held = self.held.lock().unwrap();
                let next = held.next(self.len(), self.cap).filter(|_| wanted());
                held.reading = next.is_some();
                next.map(|n| (n, held.at == Some(n)))
            };
            let Some((n, shown)) = next else { return };
            // As for the files (`view_memory::opens`): never a neighbour.
            let anyway = shown && view_memory::anyway(&self.base, &self.name, false);
            let page = self.decode(n, anyway).map(|image| {
                let halves = crate::mipmap::picture_halves(&image).into_iter().map(Arc::new).collect();
                Arc::new(Page { image: Arc::new(image), halves })
            });
            if let Err(e) = &page {
                log!("page {} of {:?}: ERROR {e}", n + 1, self.name);
            }
            self.held.lock().unwrap().keep(n, page, self.len(), self.cap);
            came();
        }
    }
}

impl Held {
    /// The next page to read: the one shown, then those near it, nearest first, as long as they
    /// fit in `cap` together. One not decoded yet counts as the one shown.
    fn next(&self, len: usize, cap: usize) -> Option<usize> {
        let at = self.at?;
        let mut taken = 0;
        for n in near(at, len) {
            match self.pages.get(&n) {
                Some(p) => taken += bytes(p),
                None => {
                    let expected = self.sizes.get(&n).or(self.sizes.get(&at)).copied().unwrap_or(0);
                    return (n == at || taken + expected <= cap).then_some(n);
                }
            }
        }
        None
    }

    /// The page `n` read; those far from the one shown, or past `cap`, are let go.
    fn keep(&mut self, n: usize, page: Read, len: usize, cap: usize) {
        self.sizes.insert(n, bytes(&page));
        self.pages.insert(n, page);
        let Some(at) = self.at else { return self.pages.clear() };
        let (mut taken, mut kept) = (0, Vec::new());
        for n in near(at, len) {
            taken += self.pages.get(&n).map_or(0, bytes);
            if n != at && taken > cap {
                break;
            }
            kept.push(n);
        }
        self.pages.retain(|n, _| kept.contains(n));
    }
}

fn bytes(page: &Read) -> usize {
    page.as_ref().map_or(0, |p| p.bytes())
}

/// The page `at` and those near it, among `len`: the next before the one before.
fn near(at: usize, len: usize) -> impl Iterator<Item = usize> {
    let around = (1..=NEAR).flat_map(move |d| [at.checked_add(d), at.checked_sub(d)]);
    std::iter::once(Some(at)).chain(around).flatten().filter(move |n| *n < len)
}

/// What the page the header of the TIFF `file` points at needs, when it is over half the RAM.
pub fn too_large(file: &[u8], name: &str, what: Use) -> Option<u64> {
    let size = file.len() as u64;
    view_memory::estimate(file, size, name, what).over_half(file.len(), size, name, crate::thumb_memory::ram())
}

#[cfg(test)]
pub(crate) mod tests;
