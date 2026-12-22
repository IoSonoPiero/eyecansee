//! The page of a TIFF the viewer shows, for what saves over the file (#439): which page a turn is
//! of, and what is drawn from a save until the pages of the new file are read.

use super::PageNow;
use crate::App;

/// The page `path`, of `len`, opens on: the one asked for (`App::show_page_of`), else the first.
pub(super) fn open_on(asked: &mut Option<(String, usize)>, path: &str, len: usize) -> usize {
    asked.take_if(|a| a.0 == path).map_or(0, |a| a.1.min(len.saturating_sub(1)))
}

impl App {
    /// The next time the viewer opens the TIFF `path`, it is on the page `at`.
    pub(crate) fn show_page_of(&mut self, path: &str, at: usize) {
        self.frames.open_on = Some((path.to_string(), at));
    }

    /// The page (from 0) of `path` the viewer shows, or goes back to once a file just saved is read
    /// again: the one a turn is of. The first of any other picture.
    pub(crate) fn page_on_screen(&self, path: &str) -> usize {
        self.viewing.and(self.frames.shown.as_ref()).filter(|s| s.path == path).map_or(0, |s| s.at)
    }

    /// The pages the viewer has of `path`, on which it shows one: what is turned is that very one.
    pub(crate) fn pages_seen(&self, path: &str) -> Option<std::sync::Arc<crate::frames::Sequence>> {
        self.frames.read.get(path).filter(|_| self.frames.has_pages(path)).cloned()
    }

    /// The page of `path` on screen is at `at` in the file as it is now (the editor found it there).
    pub(crate) fn page_found_at(&mut self, path: &str, at: usize) {
        if let Some(shown) = self.frames.shown.as_mut().filter(|s| s.path == path) {
            shown.at = at;
        }
    }

    /// "Only page 2 of 5 changes…", a paragraph for the confirmation of Save on a TIFF of several
    /// pages; empty for any other picture.
    pub(crate) fn only_this_page(&self, path: &str) -> String {
        match self.page_count(path) {
            Some(total @ 2..) => format!("\n\n{}", self.i18n.t_args("save-one-page", &[("page", &(self.page_on_screen(path) + 1).to_string()), ("total", &total.to_string())])),
            _ => String::new(),
        }
    }

    /// The TIFF `path` was written: the page on screen stays drawn until it is read from the new
    /// file, also when the page saved is another, or some were taken out; not one taken out itself.
    pub(crate) fn hold_page(&mut self, path: &str) {
        let Some(current) = self.viewing.filter(|_| self.viewed(path) && self.has_pages(path)) else { return };
        let gone = self.frames.removing.get(path).is_some_and(|gone| gone.contains(&self.page_on_screen(path)));
        if !gone && !self.held.as_ref().is_some_and(|h| h.path == path) && self.page_now(current) == PageNow::Drawn {
            self.held = crate::held::shown(&self.full, self.viewing, path, self.turn);
        }
    }

    /// The page on screen of the TIFF `path`, the file `index`, not its first, is in its texture
    /// already, read from the new file before its first page came: that one is not to take its place.
    pub(crate) fn page_in_place(&self, index: usize, path: &str) -> bool {
        let at = self.page_on_screen(path);
        at > 0 && self.frames.has_pages(path) && self.frames.drawn.get(path) == Some(&at) && matches!(self.full.get(&index), Some(Ok(_)))
    }

    /// The picture the viewer has of the TIFF `path` is of another page than the one on screen.
    pub(crate) fn other_page(&self, path: &str) -> bool {
        let asked = self.frames.open_on.as_ref().filter(|a| a.0 == path).map(|a| a.1);
        let at = asked.unwrap_or_else(|| self.page_on_screen(path));
        (self.has_pages(path) || self.frames.has_pages(path)) && at != self.frames.drawn.get(path).copied().unwrap_or(0)
    }

    /// The pages of `path`, just saved, are still to be read: its first is not to be shown in the
    /// place of the page that was on screen (`App::held_now`).
    pub(crate) fn page_awaited(&self, path: &str) -> bool {
        let again = self.frames.shown.as_ref().is_some_and(|s| s.path == path && s.again && s.at > 0);
        self.has_pages(path) && !self.frames.read.contains_key(path) && (again || self.frames.open_on.as_ref().is_some_and(|(p, at)| p == path && *at > 0))
    }
}

#[cfg(test)]
pub(crate) mod tests;
