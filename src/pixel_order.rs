//! The order by resolution of the details view (#449): a click on that title puts the open folder
//! in order of how many pixels its files have, another one the other way. It is not one of
//! `SortBy`: it holds for the folder open only, and is not remembered. A click moves the rows
//! once, with what the cache knows and what could be read at once (`Loader::load_pixels`); what
//! comes later waits for another click, so that no row moves under the mouse by itself. A folder
//! read again keeps the measures of the last click; F5 is as a click, the same way up.

use std::collections::HashMap;
use std::sync::{Arc, Weak};

use crate::App;
use crate::listing::Arrival;
use crate::source::{File, Listing};
use crate::thumb_details::{Version, version};

/// The open folder, in order of resolution.
#[derive(Default)]
pub(crate) struct ByPixels {
    dir: String,
    pub(crate) desc: bool,
    /// What the files say, as it comes; `None` for one read that does not.
    known: HashMap<Version, Option<u64>>,
    /// The measures the rows are in order by, by path; `None` until the first order is made.
    order: Option<HashMap<String, u64>>,
    /// Held while this order is asked: the reading of the files stops without it.
    asked: Arc<()>,
    /// The rows are still to be put in order for the last click.
    waiting: bool,
    /// F5, or a folder that did not answer: asked again when it comes.
    again: bool,
}

impl App {
    /// A click on the title Resolution: ascending, or the other way if it is the order there.
    pub(crate) fn sort_by_pixels(&mut self) {
        let mut order = self.grid_shown.by_pixels.take().unwrap_or_else(|| ByPixels { dir: self.dir.clone(), desc: true, ..Default::default() });
        order.desc = !order.desc;
        self.ask_pixels(order);
    }

    /// The measures `order` lacks asked for, then the rows put in order (`on_pixels`).
    fn ask_pixels(&mut self, mut order: ByPixels) {
        (order.asked, order.waiting, order.again) = (Arc::new(()), true, false);
        // What the rows show counts, even with a cache that keeps nothing.
        let shown = self.thumb_state.thumb_infos.iter();
        order.known.extend(shown.filter_map(|(v, i)| i.pixels.map(|[w, h]| (v.clone(), Some(u64::from(w) * u64::from(h))))));
        // One read that did not say is only looked for in the cache: its thumbnail may be there now.
        let missing: Vec<(File, bool)> = self.whole_listing().into_iter().flat_map(|l| &l.files).filter_map(|f| match order.known.get(&version(f)) {
            Some(Some(_)) => None,
            tried => Some((f.clone(), tried.is_none())),
        }).collect();
        let of = Arc::downgrade(&order.asked);
        self.grid_shown.by_pixels = Some(order);
        match &self.loader {
            Some(loader) if !missing.is_empty() => loader.load_pixels(of, missing),
            _ => self.on_pixels(&of, Vec::new(), true),
        }
    }

    /// Measures that came for the order asked by `of`; `sort`: time to put the rows in order, once
    /// for each click.
    pub(crate) fn on_pixels(&mut self, of: &Weak<()>, found: Vec<(Version, Option<u64>)>, sort: bool) {
        let Some(order) = self.grid_shown.by_pixels.as_mut().filter(|o| Weak::ptr_eq(of, &Arc::downgrade(&o.asked))) else { return };
        order.known.extend(found);
        if !sort || !order.waiting {
            return;
        }
        let known = std::mem::take(&mut order.known);
        let measures = self.whole_listing().map(|l| l.files.iter().filter_map(|f| Some((f.path.clone(), (*known.get(&version(f))?)?))).collect());
        let Some(order) = &mut self.grid_shown.by_pixels else { return };
        order.known = known;
        // No listing (F5 on its way, a phone locked, a server away): made when the folder comes.
        if measures.is_none() {
            order.again = true;
            return;
        }
        (order.order, order.waiting) = (measures, false);
        self.filter_sorted();
        let dir = self.dir.clone();
        let Some(Ok(old)) = self.listings.get(&dir) else { return };
        let mut new = old.clone();
        self.put_in_order(&dir, &mut new);
        // As a folder read again: selection, marks, viewer and thumbnails follow their files.
        if crate::listing::arrival(self.listings.get(&dir), &new, None) == Arrival::Swap {
            self.swap_listing(&dir, new);
            self.scroll_top = true;
            self.scroll_to_selected |= self.cursor;
        }
    }

    /// The listing `l` of `dir` in the order there is: by resolution, or the one chosen.
    pub(crate) fn put_in_order(&self, dir: &str, l: &mut Listing) {
        let by_pixels = self.grid_shown.by_pixels.as_ref().filter(|o| o.dir == dir);
        match by_pixels.and_then(|o| Some((o.order.as_ref()?, o.desc))) {
            Some((measures, desc)) => l.sort_pixels(|f| measures.get(&f.path).copied(), desc),
            None => l.sort_items(self.settings.sort_by, self.settings.sort_desc),
        }
    }

    /// The folder is left: its listing goes back to the order chosen, and the reading stops.
    pub(crate) fn leave_pixel_order(&mut self) {
        let Some(order) = self.grid_shown.by_pixels.take() else { return };
        if let Some(Ok(l)) = self.listings.get_mut(&order.dir) {
            l.sort_items(self.settings.sort_by, self.settings.sort_desc);
        }
        self.filter_sorted();
    }

    /// F5: the order made again with the files as they are then, once the folder is read.
    pub(crate) fn pixels_to_read_again(&mut self) {
        if let Some(order) = &mut self.grid_shown.by_pixels {
            order.again = true;
        }
    }

    pub(crate) fn pixels_again(&mut self) {
        if let Some(order) = self.grid_shown.by_pixels.take_if(|o| o.again) {
            self.ask_pixels(order);
        }
    }

    /// A file renamed keeps its place among the measures.
    pub(crate) fn pixels_renamed(&mut self, old: &str, new: &str) {
        let measures = self.grid_shown.by_pixels.as_mut().and_then(|o| o.order.as_mut());
        if let Some(measures) = measures && let Some(pixels) = measures.remove(old) {
            measures.insert(new.to_string(), pixels);
        }
    }
}

#[cfg(test)]
#[path = "pixel_order_tests.rs"]
mod tests;
