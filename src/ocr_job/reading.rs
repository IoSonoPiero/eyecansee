//! Pages read by the OCR engine, several at once: as many as there is free memory for (`Room`), and as
//! half of the processors. They are drawn one after the other on the thread of the job, as the PDF
//! engine does one thing at a time, and read each on its own.

use std::sync::{Condvar, Mutex, OnceLock};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use image::DynamicImage;

use super::{NO_MEMORY, Progress, Reader};
use crate::ocr_engine::{self, CANCELLED, LANGUAGE, MISSING, Page};
use crate::source::Error;

/// The memory a page being read takes for each of its pixels: 13.5 bytes the engine (measured on
/// 1/1/2027), 4 as it is drawn, 3 as the engine is given it, 4 while it is turned.
const PER_PIXEL: u64 = 25;
/// The same for any page: the engine with its languages.
const PER_PAGE: u64 = 64 << 20;
/// How often a page that waits for its place looks at Cancel.
const TICK: Duration = Duration::from_millis(50);

/// The memory that reading a picture takes, of which the engine is given `pixels` (`Reader::need`).
pub(super) fn need(pixels: u64) -> u64 {
    pixels.saturating_mul(PER_PIXEL).saturating_add(PER_PAGE)
}

/// The resolution to tell the engine of a picture whose longest side is `long` pixels and whose file says
/// `said`: never more than if it were an A4 page, as the engine takes the letters of a small picture told to be
/// at 300 dpi for stains. What a file says may be true, of a small paper or a part of a page: 150 at least
/// then, otherwise 70, the least for the engine. The page of the PDF is as large as it was: the text goes over
/// the whole of it. Measured on 1/1/2027: of pages of 800 pixels in 8 languages 27 letters in a hundred were
/// read, now 75; parts of pages really at 300 dpi lose one in a hundred at most.
pub(super) fn told(said: Option<u32>, long: u32) -> u32 {
    let a4 = (f64::from(long) / 11.69).round() as u32;
    said.unwrap_or(300).min(a4.max(if said.is_some() { 150 } else { 70 }))
}

/// A page to read, as it is seen.
pub(super) struct Sheet {
    pub(super) image: DynamicImage,
    /// What the engine is told (`told`).
    pub(super) dpi: u32,
}

/// What was read of a page.
#[derive(Debug)]
pub(super) struct Found {
    /// The quarters clockwise that put it upright.
    pub(super) turn: u8,
    /// The PDF with its text alone, of the page upright; `None`: no text.
    pub(super) text: Option<Vec<u8>>,
}

impl Reader {
    /// `image` upright, and the quarters clockwise it was turned: none when not asked to. When the engine is
    /// in doubt, the way it is read better.
    pub(super) fn upright(&self, image: DynamicImage, dpi: u32, cancel: &AtomicBool) -> Result<(DynamicImage, u8), Error> {
        let page = Page { image: &image, dpi };
        let turn = match self.turn.then(|| self.engine.turn(page, cancel)).transpose()? {
            Some(Some(t)) => t.clockwise,
            Some(None) => self.engine.better_way(page, self.languages(), cancel)?,
            None => 0,
        };
        Ok(match turn {
            90 => (image.rotate90(), 1),
            180 => (image.rotate180(), 2),
            270 => (image.rotate270(), 3),
            _ => (image, 0),
        })
    }

    fn read(&self, Sheet { image, dpi }: Sheet, cancel: &AtomicBool) -> Result<Found, Error> {
        let (image, turn) = self.upright(image, dpi, cancel)?;
        let layer = self.engine.text_layer(Page { image: &image, dpi }, self.languages(), cancel)?;
        Ok(Found { turn, text: ocr_engine::has_words(&layer).then_some(layer) })
    }
}

/// The errors every page would have: the job ends there. Any other is of one page.
fn of_all(id: &str) -> bool {
    [CANCELLED, MISSING, LANGUAGE, "pdf-engine-missing", "pdf-engine-unsafe"].contains(&id)
}

/// Every page of `wanted` drawn by `draw`, which takes `need` bytes with its reading, and read: what was
/// found in each, or why it was not. `Err`: cancelled, or an error every page would have.
pub(super) fn pages<W>(reader: &Reader, p: &Progress, wanted: &[W], need: impl Fn(&W) -> u64, mut draw: impl FnMut(&W) -> Result<Sheet, Error>) -> Result<Vec<Result<Found, Error>>, Error> {
    p.done.store(0, Ordering::Relaxed);
    p.total.store(wanted.len() as u32, Ordering::Relaxed);
    // A quarter is left to the other programs.
    let room = Room::new((reader.free)() / 4 * 3, reader.at_once);
    let found: Vec<OnceLock<Result<Found, Error>>> = wanted.iter().map(|_| OnceLock::new()).collect();
    let ended = OnceLock::new();
    let end = |slot: &OnceLock<_>, r: Result<Found, Error>| {
        match r {
            Err(e) if of_all(e.0) => {
                let _ = ended.set(e);
                p.cancel.store(true, Ordering::Relaxed);
            }
            r => _ = slot.set(r),
        }
        p.done.fetch_add(1, Ordering::Relaxed);
    };
    std::thread::scope(|s| {
        for (w, slot) in wanted.iter().zip(&found) {
            let need = need(w);
            let Some(place) = room.enter(need, &p.cancel) else { break };
            // Alone, and too large even so.
            if need > room.most && need > (reader.free)() {
                end(slot, Err((NO_MEMORY, format!("{need} bytes"))));
                continue;
            }
            match draw(w) {
                Err(e) => end(slot, Err(e)),
                Ok(sheet) => {
                    let end = &end;
                    s.spawn(move || {
                        let read = reader.read(sheet, &p.cancel);
                        drop(place);
                        end(slot, read);
                    });
                }
            }
        }
    });
    if let Some(e) = ended.into_inner() {
        return Err(e);
    }
    p.check()?;
    found.into_iter().map(|f| f.into_inner().ok_or((ocr_engine::FAILED, "a page not read".to_string()))).collect()
}

/// The memory and the processors for the pages read at once.
struct Room {
    /// The bytes taken, and by how many pages.
    taken: Mutex<(u64, usize)>,
    left: Condvar,
    most: u64,
    at_once: usize,
}

/// The place of a page in the `Room`, given back when dropped.
struct Place<'a> {
    room: &'a Room,
    need: u64,
}

impl Room {
    fn new(most: u64, at_once: usize) -> Room {
        Room { taken: Mutex::new((0, 0)), left: Condvar::new(), most, at_once }
    }

    /// The place for a page that takes `need`, once there is; one larger than the whole room waits to be
    /// alone. `None`: cancelled.
    fn enter(&self, need: u64, cancel: &AtomicBool) -> Option<Place<'_>> {
        let mut taken = self.taken.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            if cancel.load(Ordering::Relaxed) {
                return None;
            }
            let (bytes, pages) = *taken;
            if pages == 0 || (pages < self.at_once && bytes.saturating_add(need) <= self.most) {
                *taken = (bytes.saturating_add(need), pages + 1);
                return Some(Place { room: self, need });
            }
            taken = self.left.wait_timeout(taken, TICK).unwrap_or_else(|e| e.into_inner()).0;
        }
    }
}

impl Drop for Place<'_> {
    fn drop(&mut self) {
        let mut taken = self.room.taken.lock().unwrap_or_else(|e| e.into_inner());
        *taken = (taken.0.saturating_sub(self.need), taken.1 - 1);
        drop(taken);
        self.room.left.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As many as the processors and the memory allow; a page larger than the room goes alone, and
    /// Cancel frees one that waits.
    #[test]
    fn the_room_for_the_pages() {
        let (go, cancel) = (AtomicBool::new(false), AtomicBool::new(true));
        let room = Room::new(100, 3);
        let first = room.enter(40, &go).unwrap();
        let second = room.enter(60, &go).unwrap();
        assert_eq!(*room.taken.lock().unwrap(), (100, 2));
        assert!(room.enter(1, &cancel).is_none(), "the memory is full");
        drop(second);
        let small = [room.enter(1, &go), room.enter(1, &go)];
        assert_eq!(room.taken.lock().unwrap().1, 3, "the processors are all at work");
        drop((first, small));
        assert_eq!(*room.taken.lock().unwrap(), (0, 0));
        let huge = room.enter(1000, &go).unwrap();
        std::thread::scope(|s| {
            let next = s.spawn(|| room.enter(1, &go).is_some());
            drop(huge);
            assert!(next.join().unwrap(), "the next after the one alone");
        });
    }
}
