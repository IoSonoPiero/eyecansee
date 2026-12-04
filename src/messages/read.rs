//! What the loader read of a file of the open folder: its picture or its thumbnail, and its
//! metadata for the panel. Moved out of `messages.rs` on 2026-12-04 (audit 1.17).

use eframe::egui::{self, ColorImage};

use crate::mipmap::{self, Picture};
use crate::{App, meta};

impl App {
    pub(super) fn on_loaded(&mut self, ctx: &egui::Context, index: usize, thumb: bool, image: Result<ColorImage, String>, halves: Vec<ColorImage>) {
        let image = image.map_err(|e| super::kept_error(&self.i18n, e, thumb));
        let name = self.files().get(index).map(|f| f.path.clone()).unwrap_or_default();
        match &image {
            Err(e) => log!("{} {index} {name:?}: ERROR {e}", if thumb { "thumbnail" } else { "image" }),
            Ok(img) if !thumb => log!("image {index} {name:?}: {}x{}", img.size[0], img.size[1]),
            Ok(_) => {}
        }
        if thumb {
            self.generated.insert(index);
            // Its details are saved with it: asked again if they were not there before.
            if let Some(v) = self.files().get(index).map(crate::thumb_details::version)
                && !self.thumb_infos.contains_key(&v)
            {
                self.info_asked.remove(&v);
            }
            // Generated in the background far from the screen: it stays on disk only.
            if self.thumb_keep.contains(&index) {
                // Its halves here: small, and drawn down to 64 points (`mipmap`).
                let tex = image.map(|img| Picture::now(ctx, &name, img, mipmap::SMALLEST_THUMB));
                self.thumbs.insert(index, tex);
            }
        } else {
            self.pending.remove(&index);
            match image.as_ref().ok().and_then(crate::decode::own_size) {
                Some(size) => self.own_sizes.insert(name.clone(), size),
                None => self.own_sizes.remove(&name),
            };
            let tex = image.map(|img| Picture::new(ctx, &name, img, halves));
            self.full.insert(index, tex);
        }
    }

    pub(crate) fn on_meta(&mut self, index: usize, meta: Result<Option<meta::Meta>, String>) {
        if let Err(e) = &meta {
            log!("metadata {index}: ERROR {e}");
        }
        // The answers do not come in the order asked (one from the cache overtakes a slow one):
        // that of a file selected before would stay in the panel under the file selected now,
        // which is not asked again. It is in the cache for when its file is selected.
        if self.meta_asked != Some((self.generation, index)) {
            return;
        }
        // A video or an audio file without the engine: why, in words, not libmpv's error.
        let played = self.files().get(index).is_some_and(|f| crate::decode::is_played(&f.path));
        let meta = match meta {
            Err(_) if played && !crate::mpv::available() => Err(self.engine_note()),
            m => m,
        };
        self.meta = Some((index, meta));
    }
}
