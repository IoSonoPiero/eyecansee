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
    /// The one being drawn: set with `wanted` held, until it is in `made`.
    drawing: Mutex<Option<usize>>,
    made: Mutex<Vec<(usize, Result<ColorImage, String>)>>,
    busy: AtomicBool,
}

impl Small {
    /// Nothing wanted, being made or waiting for a frame.
    #[cfg(test)]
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
        let none = {
            let mut wanted = self.wanted.lock().unwrap();
            // Before `made`, where it goes before it is no longer being drawn.
            let drawing = *self.drawing.lock().unwrap();
            let made = self.made.lock().unwrap();
            *wanted = on.into_iter().filter(|n| !pictures.contains_key(n) && drawing != Some(*n) && !made.iter().any(|(m, _)| m == n)).collect();
            wanted.is_empty()
        };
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
                    let next = wanted.remove(0);
                    *small.drawing.lock().unwrap() = Some(next);
                    next
                };
                let made = draw(next);
                small.made.lock().unwrap().push((next, made));
                *small.drawing.lock().unwrap() = None;
                ctx.request_repaint();
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::channel;

    use super::*;

    /// The pages on screen are asked at every frame: the one being drawn, and one drawn whose
    /// picture no frame has taken yet, are not drawn again.
    #[test]
    fn a_page_is_drawn_once() {
        let (small, ctx, mut pictures) = (Arc::new(Small::default()), egui::Context::default(), Pictures::default());
        let drawn = Arc::new(Mutex::new(Vec::new()));
        let (begun, begins) = channel();
        let (go, goes) = channel::<()>();
        let seen = drawn.clone();
        let draw = move |n| {
            seen.lock().unwrap().push(n);
            let _ = begun.send(n);
            // Held until the test lets it go; then none is.
            let _ = goes.recv();
            Ok(ColorImage::filled([1, 1], egui::Color32::GRAY))
        };
        let frame = |pictures: &mut Pictures| small.want(&ctx, pictures, [0, 1], |_| true, |_| unreachable!("a second thread"));
        small.want(&ctx, &mut pictures, [0, 1], |_| true, draw);
        let secs = std::time::Duration::from_secs(60);
        assert_eq!(begins.recv_timeout(secs), Ok(0));
        frame(&mut pictures);
        // The first done, not taken by a frame; the second being drawn.
        go.send(()).unwrap();
        let next = begins.recv_timeout(secs);
        frame(&mut pictures);
        drop(go);
        crate::test_wait::Wait::new().until("every page drawn", || small.wanted.lock().unwrap().is_empty() && !small.busy.load(Ordering::Acquire));
        small.come(&ctx, &mut pictures);
        assert_eq!((next, &*drawn.lock().unwrap(), pictures.len()), (Ok(1), &vec![0, 1], 2));
        assert!(small.at_rest());
    }
}
