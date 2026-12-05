//! Tab and Shift+Tab between the parts of the window: the grid, the Bookmarks and Devices blocks
//! and the folder tree of the left panel (`tree`), and the boxes of a work under way (`box_keys`).

use eframe::egui;

use crate::App;
use crate::navigation::Go;
use crate::tree::Focus;

impl App {
    /// The folders of the tree that Tab goes through, and where the open one is among them.
    fn tab_rows(&self) -> (Vec<String>, Option<usize>) {
        let rows = if self.tree_split < self.tree_rows.len() { self.tree_split } else { 0 };
        let rows: Vec<String> = self.tree_rows[rows..].iter().map(|(_, d)| d.clone()).collect();
        let at = rows.iter().position(|d| *d == self.dir);
        (rows, at)
    }

    /// Tab into the tree: stay on the open folder if there is one; otherwise the first (or the
    /// last going backwards).
    fn tab_to_tree(&mut self, back: bool) {
        let (rows, at) = self.tab_rows();
        self.focus = Focus::Tree;
        let end = if back { rows.last() } else { rows.first() };
        if at.is_none() && let Some(d) = end {
            self.set_dir(d.clone());
        }
    }

    /// Tab into the grid: its first item (the last going backwards).
    fn tab_to_grid(&mut self, back: bool) {
        let n = self.items();
        self.focus = Focus::Grid;
        self.selected = if back { n.saturating_sub(1) } else { 0 };
        self.cursor = n > 0;
        self.scroll_to_selected = true;
    }

    /// Tab from the last control of the boxes under way (`box_keys`) to the first item of the
    /// grid; Shift+Tab from the first one to the tree.
    pub(crate) fn tab_out_of_boxes(&mut self, back: bool) {
        if back { self.tab_to_tree(true) } else { self.tab_to_grid(false) }
    }

    /// Tab: next image in the grid, then the bookmarks one by one (#351), then the devices, then
    /// the folders of the computer (or of the open device) one by one, then the boxes of a work
    /// under way (`box_keys`), then the grid again from the first item. Shift+Tab (`back`) goes
    /// round the same way in reverse. Where it goes: `step`.
    pub(crate) fn tab(&mut self, ctx: &egui::Context, back: bool) {
        let (rows, at) = self.tab_rows();
        let boxes = crate::box_keys::controls(ctx);
        let parts = Parts {
            items: self.items(),
            cursor: self.cursor,
            selected: self.selected,
            bookmarks: self.settings.bookmarks.len(),
            devices: self.external().len(),
            boxes: !boxes.is_empty(),
            rows: rows.len(),
            at,
        };
        match step(self.focus, back, &parts) {
            Step::NextItem => self.go(Go::Next),
            Step::PrevItem => self.go(Go::Prev),
            Step::Grid => self.tab_to_grid(back),
            Step::Bookmark(i) => self.focus_bookmark(i),
            Step::Device(i) => {
                self.focus = Focus::Devices(i);
                self.scroll_to_device = true;
            }
            Step::Tree => self.tab_to_tree(back),
            Step::Folder(i) => self.set_dir(rows[i].clone()),
            Step::FirstBox => crate::box_keys::focus(ctx, boxes[0]),
            Step::LastBox => {
                if let Some(last) = boxes.last() {
                    crate::box_keys::focus(ctx, *last);
                }
            }
        }
        ctx.request_repaint();
    }
}

/// What the parts of the window hold when Tab is pressed.
#[derive(Clone, Copy, Default)]
struct Parts {
    /// Items of the grid, whether one has the keyboard (`cursor`) and which.
    items: usize,
    cursor: bool,
    selected: usize,
    bookmarks: usize,
    devices: usize,
    /// A work under way shows its boxes (`box_keys`).
    boxes: bool,
    /// The folders of the tree that Tab goes through, and the open one among them (`tab_rows`).
    rows: usize,
    at: Option<usize>,
}

/// Where Tab or Shift+Tab goes.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Step {
    NextItem,
    PrevItem,
    /// Into the grid: its first item, the last going backwards.
    Grid,
    Bookmark(usize),
    Device(usize),
    /// Into the tree, on the folder open (`tab_to_tree`).
    Tree,
    /// The folder of the tree in this place of `tab_rows`.
    Folder(usize),
    FirstBox,
    LastBox,
}

/// The order of Tab (`back`: Shift+Tab) from the part that has the keys, without egui.
fn step(from: Focus, back: bool, p: &Parts) -> Step {
    let (n, nbm, ndev) = (p.items, p.bookmarks, p.devices);
    match (from, back) {
        (Focus::Grid, false) if n > 0 && (!p.cursor || p.selected + 1 < n) => Step::NextItem,
        (Focus::Grid, false) if nbm > 0 => Step::Bookmark(0),
        (Focus::Bookmarks(i), false) if i + 1 < nbm => Step::Bookmark(i + 1),
        (Focus::Grid | Focus::Bookmarks(_), false) if ndev > 0 => Step::Device(0),
        (Focus::Grid | Focus::Bookmarks(_), false) => Step::Tree,
        (Focus::Devices(i), false) if i + 1 < ndev => Step::Device(i + 1),
        (Focus::Devices(_), false) => Step::Tree,
        (Focus::Tree, false) => match p.at {
            Some(at) if at + 1 < p.rows => Step::Folder(at + 1),
            _ if p.boxes => Step::FirstBox,
            _ => Step::Grid,
        },
        (Focus::Grid, true) if p.cursor && p.selected > 0 => Step::PrevItem,
        (Focus::Grid, true) if p.boxes => Step::LastBox,
        (Focus::Grid, true) => Step::Tree,
        (Focus::Tree, true) => match p.at {
            Some(at) if at > 0 => Step::Folder(at - 1),
            _ if ndev > 0 => Step::Device(ndev - 1),
            _ if nbm > 0 => Step::Bookmark(nbm - 1),
            _ => Step::Grid,
        },
        (Focus::Devices(i), true) if i > 0 => Step::Device(i - 1),
        (Focus::Devices(_), true) if nbm > 0 => Step::Bookmark(nbm - 1),
        (Focus::Devices(_), true) => Step::Grid,
        (Focus::Bookmarks(i), true) if i > 0 && nbm > 0 => Step::Bookmark((i - 1).min(nbm - 1)),
        (Focus::Bookmarks(_), true) => Step::Grid,
    }
}

#[cfg(test)]
mod tests {
    use super::{Parts, Step, step};
    use crate::tree::Focus;

    /// Five items, the third with the keyboard, two bookmarks, two devices, no work under way.
    fn parts() -> Parts {
        Parts { items: 5, cursor: true, selected: 2, bookmarks: 2, devices: 2, ..Parts::default() }
    }

    /// The grid goes item by item, then to the first bookmark; backwards to the last box of a
    /// work under way, or to the tree.
    #[test]
    fn the_grid_item_by_item() {
        let p = parts();
        assert_eq!(step(Focus::Grid, false, &p), Step::NextItem);
        assert_eq!(step(Focus::Grid, true, &p), Step::PrevItem);
        // No item with the keyboard yet: Tab gives it to the first.
        assert_eq!(step(Focus::Grid, false, &Parts { cursor: false, ..p }), Step::NextItem);
        let last = Parts { selected: 4, ..p };
        assert_eq!(step(Focus::Grid, false, &last), Step::Bookmark(0));
        assert_eq!(step(Focus::Grid, false, &Parts { bookmarks: 0, ..last }), Step::Device(0));
        assert_eq!(step(Focus::Grid, false, &Parts { bookmarks: 0, devices: 0, ..last }), Step::Tree);
        // An empty folder: straight on.
        assert_eq!(step(Focus::Grid, false, &Parts { items: 0, cursor: false, selected: 0, ..p }), Step::Bookmark(0));
        let first = Parts { selected: 0, ..p };
        assert_eq!(step(Focus::Grid, true, &first), Step::Tree);
        assert_eq!(step(Focus::Grid, true, &Parts { boxes: true, ..first }), Step::LastBox);
    }

    /// #351: the bookmarks one by one, then the devices (without, the tree); backwards to the
    /// grid.
    #[test]
    fn the_bookmarks_one_by_one() {
        let p = parts();
        assert_eq!(step(Focus::Bookmarks(0), false, &p), Step::Bookmark(1));
        assert_eq!(step(Focus::Bookmarks(1), false, &p), Step::Device(0));
        assert_eq!(step(Focus::Bookmarks(1), false, &Parts { devices: 0, ..p }), Step::Tree);
        assert_eq!(step(Focus::Bookmarks(1), true, &p), Step::Bookmark(0));
        assert_eq!(step(Focus::Bookmarks(0), true, &p), Step::Grid);
        // On a bookmark just removed: the last one left.
        assert_eq!(step(Focus::Bookmarks(5), true, &p), Step::Bookmark(1));
    }

    /// The devices one by one, then the tree; backwards to the last bookmark (without, the grid).
    #[test]
    fn the_devices_one_by_one() {
        let p = parts();
        assert_eq!(step(Focus::Devices(0), false, &p), Step::Device(1));
        assert_eq!(step(Focus::Devices(1), false, &p), Step::Tree);
        assert_eq!(step(Focus::Devices(1), true, &p), Step::Device(0));
        assert_eq!(step(Focus::Devices(0), true, &p), Step::Bookmark(1));
        assert_eq!(step(Focus::Devices(0), true, &Parts { bookmarks: 0, ..p }), Step::Grid);
    }
}
