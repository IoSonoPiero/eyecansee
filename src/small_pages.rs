//! The small pictures of the pages of a document in a window or a page of their own (the TIFF's
//! Extract and Remove, `pages_page.rs`): only those of the pages on screen are made, on a thread of
//! their own, by what is given (`Small::want`), and those far from them are let go.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};

/// The long side of the small pictures, in pixels: twice their size on screen, for a sharp one.
pub(crate) const SIDE: u32 = 256;
/// The small pictures kept around those on screen: beyond them they are made again.
pub(crate) const KEPT: usize = 60;

/// The small pictures made, by page of the file (from 0); `Err`: the page cannot be read.
pub(crate) type Pictures = HashMap<usize, Result<TextureHandle, ()>>;

/// The small pictures being made, on a thread of its own.
#[derive(Default)]
pub(crate) struct Small {
    /// Those on screen and not made yet.
    pub(crate) wanted: Mutex<Vec<usize>>,
    made: Mutex<Vec<(usize, Result<ColorImage, String>)>>,
    busy: AtomicBool,
}

impl Small {
    /// Nothing wanted, being made or waiting for a frame.
    #[cfg(all(test, feature = "pdf"))]
    pub(crate) fn at_rest(&self) -> bool {
        self.wanted.lock().unwrap().is_empty() && !self.busy.load(Ordering::Acquire) && self.made.lock().unwrap().is_empty()
    }

    /// The small pictures made since the last frame, on the graphics card.
    pub(crate) fn come(&self, ctx: &egui::Context, pictures: &mut Pictures) {
        for (n, made) in std::mem::take(&mut *self.made.lock().unwrap()) {
            let tex = made.map(|image| ctx.load_texture(format!("page {}", n + 1), image, TextureOptions::LINEAR));
            pictures.insert(n, tex.map_err(|e| log!("pages: page {} small: ERROR {e}", n + 1)));
        }
    }

    /// The pages `on` are on screen: their small pictures are made by `draw`, those not `near` them
    /// let go. By page of the file, in any order: the pages of a PDF may have been moved.
    pub(crate) fn want(self: &Arc<Self>, ctx: &egui::Context, pictures: &mut Pictures, on: impl IntoIterator<Item = usize>, near: impl Fn(usize) -> bool, draw: impl Fn(usize) -> Result<ColorImage, String> + Send + 'static) {
        pictures.retain(|n, _| near(*n));
        let missing: Vec<usize> = on.into_iter().filter(|n| !pictures.contains_key(n)).collect();
        let none = missing.is_empty();
        *self.wanted.lock().unwrap() = missing;
        if none || self.busy.swap(true, Ordering::AcqRel) {
            return;
        }
        let (small, ctx) = (self.clone(), ctx.clone());
        crate::logging::spawn_named("small-pages", move || {
            // Until none is wanted, or the window is closed.
            while Arc::strong_count(&small) > 1 {
                let next = {
                    let mut wanted = small.wanted.lock().unwrap();
                    if wanted.is_empty() {
                        small.busy.store(false, Ordering::Release);
                        return;
                    }
                    wanted.remove(0)
                };
                let made = draw(next);
                small.made.lock().unwrap().push((next, made));
                ctx.request_repaint();
            }
        });
    }
}
