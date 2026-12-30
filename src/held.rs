//! A picture kept on screen after a save (RF): what the viewer showed stays, drawn as it was,
//! until the file saved is read, never "Loading" in its place. Save as… beside the original
//! first keeps the original drawn turned until the viewer goes to the new file, then the new
//! file's own picture, made by the Save as… page, until it is read.

use crate::App;
use crate::mipmap::Picture;
use crate::transform::Turn;

/// A picture drawn for the file `path` until its own is read (`App::held_now`).
pub(crate) struct Held {
    pub(crate) path: String,
    pub(crate) tex: Picture,
    /// Turned as it was shown.
    pub(crate) turn: Turn,
    /// The same picture as before, of the same size once turned: the zoom and the place in it
    /// stay when the viewer goes to `path` from another file.
    pub(crate) keep_zoom: bool,
}

/// Save as… beside the original, from the viewer, until the viewer shows the new file: the
/// original stays drawn with its `turn`, no longer a change (`App::turn_changed`); then the new
/// file is drawn with `held` until read (`App::end_turn_saved_as`).
pub(crate) struct SavedAs {
    pub(crate) original: String,
    pub(crate) turn: Turn,
    pub(crate) new: String,
    pub(crate) held: Option<Held>,
}

/// The picture of the viewer (`viewing`, in `full`), turned by `turn`, held for `path`: saved over
/// itself, it stays until the file written is read.
pub(crate) fn shown(full: &std::collections::HashMap<usize, Result<Picture, String>>, viewing: Option<usize>, path: &str, turn: Turn) -> Option<Held> {
    let Some(Ok(tex)) = viewing.and_then(|i| full.get(&i)) else { return None };
    Some(Held { path: path.to_string(), tex: tex.clone(), turn, keep_zoom: true })
}

impl App {
    /// What the viewer draws for the file `current` in place of "Loading": the picture held for
    /// it, its turn, and whether the zoom stays. The picture held goes once the file's own is
    /// read (or could not be: its error is shown), or once the viewer shows another file.
    pub(crate) fn held_now(&mut self, current: usize) -> Option<(Picture, Turn, bool)> {
        let h = self.held.as_ref()?;
        let here = self.files().get(current).is_some_and(|f| f.path == h.path);
        // Of a TIFF its first page is read before the one shown (#439).
        let waits = self.page_now(current) == crate::frames_view::PageNow::Waiting;
        match self.full.get(&current).filter(|_| !waits) {
            None if here => return Some((h.tex.clone(), h.turn, h.keep_zoom)),
            // A page after the first of a TIFF saved: the file's own picture is its first page.
            Some(Ok(_)) if here && self.turn.is_none() && self.page_awaited(&h.path) => return Some((h.tex.clone(), h.turn, h.keep_zoom)),
            // The very picture held (a Save not written yet): drawn as usual.
            Some(Ok(t)) if here && t.id() == h.tex.id() => return None,
            // The file not written yet (the editor's), or written beside and not listed yet: kept
            // for when the viewer shows it.
            _ if self.saving.has(&self.base, &h.path) || self.select_after.as_deref() == Some(h.path.as_str()) => return None,
            _ => {}
        }
        log!("viewer: the picture held for {:?} let go", h.path);
        self.held = None;
        None
    }

    /// A listing in which the file in the viewer, `v` in the old one, changed (written over, or
    /// changed on the disk): its picture, dropped with the listing, stays until read again.
    pub(crate) fn hold_read_again(&mut self, v: usize, path: String) {
        // Of a TIFF just saved the first page may have come before the listing: what is held stays (#439).
        if let Some(Ok(tex)) = self.full.get(&v).filter(|_| !self.other_page(&path)) {
            self.held = Some(Held { path, tex: tex.clone(), turn: self.turn, keep_zoom: true });
        }
    }

    /// Save as… beside the original went well (`viewer_saved_as`): the viewer goes to the new file
    /// `path` once listed, drawn meanwhile with `preview`, the page's picture of the new file;
    /// until then the original stays drawn as it was, turned (`SavedAs`).
    pub(crate) fn saved_as_beside(&mut self, path: &str, preview: Option<Picture>) {
        let original = self.viewing.and_then(|i| self.files().get(i)).map(|f| f.path.clone());
        // Of the same size as the original turned: the same picture, seen as closely.
        let held = preview.map(|tex| Held { path: path.to_string(), keep_zoom: self.as_shown(&tex), tex, turn: Turn::default() });
        // The same picture: until the new file is read, its own size is the original's, turned.
        // The zoom's percentages count it; without it a photo larger than a texture had a lower
        // largest zoom, and came down to it for good (D11 of 16/12).
        if held.as_ref().is_some_and(|h| h.keep_zoom)
            && let Some(&[w, h]) = original.as_ref().and_then(|o| self.own_sizes.get(o))
        {
            self.own_sizes.insert(path.to_string(), if self.turn.sideways() { [h, w] } else { [w, h] });
        }
        // Saved, also when it was just renamed or pasted: the viewer goes to it.
        (self.select_after, self.grid_only) = (Some(path.to_string()), None);
        self.select_saved();
        match original.filter(|o| self.viewed(o)) {
            Some(original) => self.turn_saved_as = Some(SavedAs { original, turn: self.turn, new: path.to_string(), held }),
            None if self.viewed(path) => self.held = held,
            None => {}
        }
    }

    /// Of the same size as the picture shown, turned: the same picture, seen as closely.
    fn as_shown(&self, p: &Picture) -> bool {
        self.viewing.and_then(|i| self.full.get(&i)).is_some_and(|t| t.as_ref().is_ok_and(|t| crate::paint::turned_size(t, self.turn) == p.resolution_vec2()))
    }

    /// The picture of a file the editor saved over the viewer (`Msg::Held`), sent before the save
    /// ends: the viewer draws it once the page closes, until the file is read; not for the file of
    /// that path of another place.
    pub(crate) fn on_held(&mut self, ctx: &eframe::egui::Context, base: &str, path: String, halved: crate::mipmap::Halved) {
        if self.viewing.is_none() || !self.place_open(base) {
            return;
        }
        let tex = Picture::halved(ctx, &path, halved);
        self.held = Some(Held { path, keep_zoom: self.as_shown(&tex), tex, turn: Turn::default() });
    }

    /// Every frame: the turn of a Save as… (`turn_saved_as`) is let go once the viewer left the
    /// original (for the new file, which has it in its pixels: drawn with the picture held until
    /// read) or the turn changed. Waiting for the new file ended otherwise, the viewer still on
    /// the original: the original is shown as it is on disk, never as changed.
    pub(crate) fn end_turn_saved_as(&mut self) {
        let Some(s) = &self.turn_saved_as else { return };
        let still = self.viewed(&s.original) && s.turn == self.turn;
        if still && self.select_after.as_deref() == Some(s.new.as_str()) {
            return;
        }
        let Some(s) = self.turn_saved_as.take() else { return };
        log!("save as: turn of {:?} let go (still on it: {still})", s.original);
        if still {
            self.turn = Default::default();
        }
        if self.viewed(&s.new) {
            self.held = s.held;
        }
    }
}
