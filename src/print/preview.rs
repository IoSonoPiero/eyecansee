//! What the preview of the print window shows (#385, PS4), one sheet at a time, without the
//! interface: a small picture of it, and the size it is laid out with. Where it goes on the paper
//! is worked out as the print does, with `print_layout::page_at` and that size, so the preview
//! shows what comes out. The sheets are made by `Maker`, one at a time on a thread, only the last
//! one asked for.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use eframe::egui;
use image::{DynamicImage, RgbaImage};
use tokio::runtime::Handle;

use super::app::Job;
use super::tiff_pages::Open;
use crate::print_layout;
use crate::source::{File, Store};

/// One sheet of a print, for the print window.
pub(crate) struct Preview {
    /// On white, as on the paper: about `SHOWN` pixels.
    pub(crate) thumb: egui::ColorImage,
    /// The pixels and the density it is printed with, never the small picture's, whose size on
    /// paper would come out wrong (`print_layout::natural_dpi`). A PDF's page: those of its true
    /// size, which place it with every scaling, so it stays good when the scaling is changed in
    /// the window (`pdf_pages::shown`).
    pub(crate) item: print_layout::Item,
    /// A PDF's page: laid out with the PDFs' scaling (`Choices::layout`).
    pub(crate) pdf: bool,
}

/// The longer side in pixels of the small picture, about that of the sheet in the window on a
/// screen with small pixels, and the most for a long one.
const SHOWN: u32 = 1000;
const MOST_SHOWN: u32 = 2048;

/// The longer side of the small picture of `width` × `height` pixels: `SHOWN`, more for a long
/// narrow one, of which `Fill` shows a part as large as the sheet.
fn shown_side(width: u32, height: u32) -> u32 {
    let (long, short) = (f64::from(width.max(height)), f64::from(width.min(height).max(1)));
    // 0.7: the short side of an A4 sheet over its long one.
    ((f64::from(SHOWN) * 0.7 * long / short) as u32).clamp(SHOWN, MOST_SHOWN)
}

/// `pixels` as they look on the paper, no larger than they are shown. Reduced first, then put on
/// white, as the print does.
fn small(pixels: RgbaImage) -> egui::ColorImage {
    let side = shown_side(pixels.width(), pixels.height());
    let small = super::on_white(&crate::reduce::fit(&DynamicImage::ImageRgba8(pixels), side));
    egui::ColorImage::from_rgb([small.width() as usize, small.height() as usize], small.as_raw())
}

/// Sheet `sheet` (from 0) of `job` for the print window; `None` when it cannot be read, or is too
/// large for the memory, as in the print. An image is read and decoded as the print does
/// (`app::sheet`), then only the small picture stays; a PDF's page is drawn small. On a thread of
/// its own, blocking. `open`: the TIFF of the sheet made before, read once for all its pages
/// (TIFAN); gone after a sheet that could not be read, so that the file is tried again.
pub(super) fn preview(rt: &Handle, store: &Store, job: &Job, listed: &[Option<File>], sheet: usize, open: &mut Open) -> Option<Preview> {
    #[cfg(feature = "pdf")]
    if let super::sheets::Part::Page(file, page) = *job.parts.get(sheet)?
        && let Some(Some(Ok(doc))) = job.docs.get(file)
    {
        *open = None;
        let (pixels, item) = super::pdf_pages::shown(doc, page, job.hidden.as_deref(), shown_side)?;
        return Some(Preview { thumb: small(pixels), item, pdf: true });
    }
    let Some(picture) = super::app::sheet(rt, store, job, listed, sheet, open) else {
        *open = None;
        return None;
    };
    let (width, height) = picture.pixels.dimensions();
    let item = print_layout::Item { width, height, density: picture.density };
    Some(Preview { thumb: small(picture.pixels), item, pdf: false })
}

/// A sheet made: which one, and `None` when it cannot be read.
pub(super) type Made = (usize, Option<Preview>);

#[derive(Default)]
struct State {
    /// The sheet to make next.
    wanted: Option<usize>,
    /// A thread is making one.
    busy: bool,
    made: Option<Made>,
}

/// The sheets of the print window while it is open, made one at a time on a thread: with ◀ ▶ held
/// down over large photos, or a PDF of a thousand pages, never two in memory. One asked for while
/// another is made takes its place: that one is thrown away, those in between are never made.
/// Dropped (the window closed), what is under way is thrown away at its end.
pub(super) struct Maker {
    rt: Handle,
    state: Arc<Mutex<State>>,
    make: Arc<dyn Fn(usize) -> Option<Preview> + Send + Sync>,
    ready: Arc<dyn Fn() + Send + Sync>,
}

impl Maker {
    /// Of `job`, its files `listed` as their folders list them; `ready` is called on the thread
    /// when a sheet can be taken (`take`): to repaint the window.
    pub(super) fn new(rt: &Handle, store: Store, job: Job, listed: Vec<Option<File>>, ready: impl Fn() + Send + Sync + 'static) -> Maker {
        // One sheet is made at a time (`work`): the lock never waits. It goes with the window.
        let (handle, open) = (rt.clone(), Mutex::new(Open::None));
        Maker::with(rt, move |sheet| preview(&handle, &store, &job, &listed, sheet, &mut locked(&open)), ready)
    }

    fn with(rt: &Handle, make: impl Fn(usize) -> Option<Preview> + Send + Sync + 'static, ready: impl Fn() + Send + Sync + 'static) -> Maker {
        Maker { rt: rt.clone(), state: Arc::default(), make: Arc::new(make), ready: Arc::new(ready) }
    }

    /// Asks for sheet `sheet` (from 0), in place of any other asked for and not taken yet.
    pub(super) fn show(&self, sheet: usize) {
        let mut state = locked(&self.state);
        (state.wanted, state.made) = (Some(sheet), None);
        if std::mem::replace(&mut state.busy, true) {
            return;
        }
        drop(state);
        let (state, make, ready) = (self.state.clone(), self.make.clone(), self.ready.clone());
        self.rt.spawn_blocking(move || work(&state, &*make, &*ready));
    }

    /// The last sheet asked for, once made; once.
    pub(super) fn take(&self) -> Option<Made> {
        locked(&self.state).made.take()
    }
}

impl Drop for Maker {
    fn drop(&mut self) {
        locked(&self.state).wanted = None;
    }
}

fn locked<T>(it: &Mutex<T>) -> MutexGuard<'_, T> {
    it.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Makes the sheet wanted, then the one asked for meanwhile, until there is none.
fn work(state: &Mutex<State>, make: &dyn Fn(usize) -> Option<Preview>, ready: &dyn Fn()) {
    loop {
        let sheet = {
            let mut s = locked(state);
            let Some(sheet) = s.wanted else {
                s.busy = false;
                return;
            };
            sheet
        };
        // A fault in a decoder is a sheet that cannot be read, not a window that waits for ever.
        let made = catch_unwind(AssertUnwindSafe(|| make(sheet))).unwrap_or_else(|payload| {
            log!("print: a fault in the preview: {}", crate::edit_page::fault_text(&*payload));
            None
        });
        let mut s = locked(state);
        if s.wanted == Some(sheet) {
            (s.wanted, s.made) = (None, Some((sheet, made)));
            drop(s);
            ready();
        }
    }
}

#[cfg(test)]
mod tests;
