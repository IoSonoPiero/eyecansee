//! The page of a TIFF the viewer shows, for what saves over the file (#439): which page a turn is
//! of, and what is drawn from a save until the pages of the new file are read.

use eframe::egui;

use crate::App;

impl App {
    /// The page (from 0) of `path` the viewer shows, or goes back to once a file just saved is read
    /// again: the one a turn is of. The first of any other picture.
    pub(crate) fn page_on_screen(&self, path: &str) -> usize {
        self.viewing.and(self.frames.shown.as_ref()).filter(|s| s.path == path).map_or(0, |s| s.at)
    }

    /// "Only page 2 of 5 changes…", a paragraph for the confirmation of Save on a TIFF of several
    /// pages; empty for any other picture.
    pub(crate) fn only_this_page(&self, path: &str) -> String {
        match self.page_count(path) {
            Some(total @ 2..) => format!("\n\n{}", self.i18n.t_args("save-one-page", &[("page", &(self.page_on_screen(path) + 1).to_string()), ("total", &total.to_string())])),
            _ => String::new(),
        }
    }

    /// The viewer went to another page of `path` while the turn of the one it showed is saved: the
    /// turn is not of this page, neither is the picture held for the file.
    pub(super) fn page_left_while_saved(&mut self, ctx: &egui::Context, path: &str) {
        if !self.saving.contains(path) {
            return;
        }
        self.turn = Default::default();
        // The texture held is the one the pages are drawn in: with this page in it from now.
        if let Some(current) = self.viewing {
            self.frames_tick(ctx, current);
        }
        let drawn = self.frames.shown.as_ref().is_some_and(|s| s.drawn == Some(s.at));
        self.held.take_if(|h| h.path == path && !drawn);
        if let Some(h) = self.held.as_mut().filter(|h| h.path == path) {
            h.turn = Default::default();
        }
    }

    /// The pages of `path`, just saved, are still to be read: its first is not to be shown in the
    /// place of the page that was on screen (`App::held_now`).
    pub(crate) fn page_awaited(&self, path: &str) -> bool {
        self.has_pages(path) && self.frames.shown.as_ref().is_some_and(|s| s.path == path && s.again && s.at > 0)
    }
}

#[cfg(test)]
mod tests;
