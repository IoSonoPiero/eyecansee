//! Tab and Shift+Tab between the parts of the window: the grid, the Bookmarks, Devices and Network
//! blocks and the folder tree of the left panel (`tree`), and the boxes of a work under way
//! (`box_keys`).

use eframe::egui;

use crate::App;
use crate::navigation::Go;
use crate::tree::Focus;

pub(crate) mod said;

/// Before the controls Tab passes over (the menus of the bar) are drawn: one of them that got the
/// keyboard from Shift+Tab gives it on to the control before the first of them, or to the last of
/// the window. Not once they are drawn: egui goes back to the control it drew last, and gave the
/// keyboard to the last of them again.
pub(crate) fn pass_back(ctx: &egui::Context, of_them: impl Fn(egui::Id) -> bool) {
    let back = |m: &egui::Memory| m.focused().filter(|_| m.focused_via() == Some(egui::FocusDirection::Previous));
    if let Some(id) = ctx.memory(back).filter(|id| of_them(*id)) {
        ctx.memory_mut(|m| {
            m.surrender_focus(id);
            m.move_focus(egui::FocusDirection::Previous);
        });
    }
}

/// A control Tab passes over, just drawn: the keyboard Tab gave it goes on to the next one drawn.
pub(crate) fn pass_on(r: &egui::Response) {
    if r.has_focus() && r.ctx.memory(|m| m.focused_via()) == Some(egui::FocusDirection::Next) {
        r.ctx.memory_mut(|m| {
            m.surrender_focus(r.id);
            m.move_focus(egui::FocusDirection::Next);
        });
    }
}

/// The controls egui draws itself, by the English name it gives them in every language, and the
/// text that names them.
const EGUI_NAMES: [(&str, &str); 3] = [("Close window", "notice-close"), ("Color", "new-colour"), ("Resize panel", "panel-resize")];

/// Once everything is drawn, the names a screen reader has of egui's own controls: in the language
/// of the program (`EGUI_NAMES`), and the rows after the first of a link on more than one, stops of
/// Tab of their own that egui leaves without a name, the link's.
fn name_egui_controls(ctx: &egui::Context, i18n: &crate::i18n::I18n) {
    use egui::accesskit::Role;
    let layers: Vec<Vec<(egui::Id, bool)>> = ctx.viewport(|v| {
        let asked = v.this_pass.accesskit_state.is_some();
        let layers = v.this_pass.widgets.layers().filter(|_| asked);
        layers.map(|(_, w)| w.iter().map(|w| (w.id, w.sense.is_focusable())).collect()).collect()
    });
    said::lists(ctx, &layers.iter().flatten().map(|w| w.0).collect::<Vec<_>>());
    for layer in layers {
        // The link just before, when nothing else is drawn between.
        let mut link: Option<String> = None;
        for (id, stop) in layer {
            let before = link.take();
            if !stop {
                continue;
            }
            link = ctx.accesskit_node_builder(id, |node| {
                if let Some((_, text)) = EGUI_NAMES.iter().find(|(name, _)| node.label() == Some(name)) {
                    node.set_label(i18n.t(text));
                }
                if let Some(name) = before.filter(|_| node.role() == Role::Unknown && node.label().is_none()) {
                    node.set_role(Role::Link);
                    node.set_label(name);
                }
                node.label().filter(|_| node.role() == Role::Link).map(str::to_string)
            }).flatten();
        }
    }
}

/// Where a screen reader hears only in words whether a row of the tree is open: AccessKit does not
/// give the state on to it on Linux (accesskit_atspi_common 0.21); it does on Windows.
const OPEN_IN_WORDS: bool = cfg!(target_os = "linux");

/// A screen reader (or another program that reads the window) is there: egui makes its tree.
pub(crate) fn reader_asked(ctx: &egui::Context) -> bool {
    ctx.viewport(|v| v.this_pass.accesskit_state.is_some())
}

impl App {
    /// The item drawn in `r` is the one the arrows and Tab are on: said to a screen reader, which
    /// heard nothing in the grid and in the left panel, where no control of egui has the keyboard.
    /// egui then gives it to the window, and the window says which of its items has it: egui's own
    /// keyboard does not move. The first one said in a frame stays: a folder on two rows of the
    /// tree has the keys on the first (`tree_keys`). Nothing under a window, the guide or a menu
    /// (not by `top_modal_layer`, which still has a window closed the frame before), nor when no
    /// screen reader asked.
    pub(crate) fn reader_on(&self, r: &egui::Response) {
        let ctx = &r.ctx;
        if !reader_asked(ctx) || !self.keys_free() || self.first_start.is_some() || self.help.open || egui::Popup::is_any_open(ctx) {
            return;
        }
        ctx.accesskit_node_builder(egui::accesskit_root_id(), |window| {
            if window.active_descendant().is_none() {
                window.set_active_descendant(r.id.accesskit_id());
            }
        });
    }

    /// The folder `name` drawn in `r`: a screen reader says that it is one.
    pub(crate) fn folder_said(&self, r: &egui::Response, name: &str) {
        self.kind_said(r, name, "column-folder");
    }

    /// What `r` is (`kind`, a text), after its `name`, for a screen reader.
    fn kind_said(&self, r: &egui::Response, name: &str, kind: &str) {
        r.ctx.accesskit_node_builder(r.id, |node| node.set_label(format!("{name}, {}", self.i18n.t(kind))));
    }

    /// The name of a row of the tree, `selected` when its folder is the one in use, `open` when the
    /// folders in it are shown (→ and ←): told as a state, and in words where the state does not
    /// reach the reader (`OPEN_IN_WORDS`), of a disk too.
    pub(crate) fn tree_row_said(&self, r: &egui::Response, name: &str, folder: bool, (selected, open): (bool, bool)) {
        r.ctx.accesskit_node_builder(r.id, |node| node.set_expanded(open));
        if OPEN_IN_WORDS {
            self.kind_said(r, name, if open { "tree-row-open" } else { "tree-row-closed" });
        } else if folder {
            self.folder_said(r, name);
        }
        if selected && self.focus == Focus::Tree {
            self.reader_on(r);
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
        if back { self.focus = Focus::Tree } else { self.tab_to_grid(false) }
    }

    /// Tab: next image in the grid, then the bookmarks one by one (#351), then the devices, then
    /// the network folders (#429), then the tree in one stop (#386: the arrows go from folder to folder), then the boxes of a work
    /// under way (`box_keys`), then the grid again from the first item. Shift+Tab (`back`) goes
    /// round the same way in reverse. Where it goes: `step`.
    pub(crate) fn tab(&mut self, ctx: &egui::Context, back: bool) {
        let boxes = crate::box_keys::controls(ctx);
        let parts = Parts {
            items: self.items(),
            cursor: self.cursor,
            selected: self.selected,
            bookmarks: self.settings.bookmarks.len(),
            devices: self.external().len(),
            network: self.network_rows().len(),
            boxes: !boxes.is_empty(),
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
            Step::Network(i) => self.focus_network(i),
            // The keys alone: no folder opens, also with the open one not in the tree (D488).
            Step::Tree => self.focus = Focus::Tree,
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
    /// Rows of the Network block.
    network: usize,
    /// A work under way shows its boxes (`box_keys`).
    boxes: bool,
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
    Network(usize),
    /// Into the tree, on the folder open.
    Tree,
    FirstBox,
    LastBox,
}

/// The order of Tab (`back`: Shift+Tab) from the part that has the keys, without egui.
fn step(from: Focus, back: bool, p: &Parts) -> Step {
    let (n, nbm, ndev, nnet) = (p.items, p.bookmarks, p.devices, p.network);
    match (from, back) {
        (Focus::Grid, false) if n > 0 && (!p.cursor || p.selected + 1 < n) => Step::NextItem,
        (Focus::Grid, false) if nbm > 0 => Step::Bookmark(0),
        (Focus::Bookmarks(i), false) if i + 1 < nbm => Step::Bookmark(i + 1),
        (Focus::Grid | Focus::Bookmarks(_), false) if ndev > 0 => Step::Device(0),
        (Focus::Devices(i), false) if i + 1 < ndev => Step::Device(i + 1),
        (Focus::Grid | Focus::Bookmarks(_) | Focus::Devices(_), false) if nnet > 0 => Step::Network(0),
        (Focus::Network(i), false) if i + 1 < nnet => Step::Network(i + 1),
        (Focus::Grid | Focus::Bookmarks(_) | Focus::Devices(_) | Focus::Network(_), false) => Step::Tree,
        // The tree is one stop, whatever folder has the keys (#386).
        (Focus::Tree, false) if p.boxes => Step::FirstBox,
        (Focus::Tree, false) => Step::Grid,
        (Focus::Grid, true) if p.cursor && p.selected > 0 => Step::PrevItem,
        (Focus::Grid, true) if p.boxes => Step::LastBox,
        (Focus::Grid, true) => Step::Tree,
        (Focus::Tree, true) if nnet > 0 => Step::Network(nnet - 1),
        (Focus::Network(i), true) if i > 0 && nnet > 0 => Step::Network((i - 1).min(nnet - 1)),
        (Focus::Tree | Focus::Network(_), true) if ndev > 0 => Step::Device(ndev - 1),
        (Focus::Devices(i), true) if i > 0 && ndev > 0 => Step::Device((i - 1).min(ndev - 1)),
        (Focus::Tree | Focus::Network(_) | Focus::Devices(_), true) if nbm > 0 => Step::Bookmark(nbm - 1),
        (Focus::Tree | Focus::Network(_) | Focus::Devices(_), true) => Step::Grid,
        (Focus::Bookmarks(i), true) if i > 0 && nbm > 0 => Step::Bookmark((i - 1).min(nbm - 1)),
        (Focus::Bookmarks(_), true) => Step::Grid,
    }
}

#[cfg(test)]
#[path = "reader_tests.rs"]
mod reader_tests;

#[cfg(test)]
mod tests {
    use super::{Parts, Step, step};
    use crate::tree::Focus;

    /// Five items, the third with the keyboard, two bookmarks, two devices, two network folders, no
    /// work under way.
    fn parts() -> Parts {
        Parts { items: 5, cursor: true, selected: 2, bookmarks: 2, devices: 2, network: 2, ..Parts::default() }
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
        assert_eq!(step(Focus::Grid, false, &Parts { bookmarks: 0, devices: 0, ..last }), Step::Network(0));
        assert_eq!(step(Focus::Grid, false, &Parts { bookmarks: 0, devices: 0, network: 0, ..last }), Step::Tree);
        // An empty folder: straight on.
        assert_eq!(step(Focus::Grid, false, &Parts { items: 0, cursor: false, selected: 0, ..p }), Step::Bookmark(0));
        let first = Parts { selected: 0, ..p };
        assert_eq!(step(Focus::Grid, true, &first), Step::Tree);
        assert_eq!(step(Focus::Grid, true, &Parts { boxes: true, ..first }), Step::LastBox);
    }

    /// #351: the bookmarks one by one, then the devices (without, the network folders, then the
    /// tree); backwards to the grid.
    #[test]
    fn the_bookmarks_one_by_one() {
        let p = parts();
        assert_eq!(step(Focus::Bookmarks(0), false, &p), Step::Bookmark(1));
        assert_eq!(step(Focus::Bookmarks(1), false, &p), Step::Device(0));
        assert_eq!(step(Focus::Bookmarks(1), false, &Parts { devices: 0, ..p }), Step::Network(0));
        assert_eq!(step(Focus::Bookmarks(1), false, &Parts { devices: 0, network: 0, ..p }), Step::Tree);
        assert_eq!(step(Focus::Bookmarks(1), true, &p), Step::Bookmark(0));
        assert_eq!(step(Focus::Bookmarks(0), true, &p), Step::Grid);
        // On a bookmark just removed: the last one left.
        assert_eq!(step(Focus::Bookmarks(5), true, &p), Step::Bookmark(1));
    }

    /// #386: the tree is one stop: Tab goes on to the grid (or the boxes of a work under way),
    /// Shift+Tab back to the last network folder, the last device, the last bookmark or the grid.
    #[test]
    fn the_tree_in_one_stop() {
        let p = parts();
        assert_eq!(step(Focus::Tree, false, &p), Step::Grid);
        assert_eq!(step(Focus::Tree, false, &Parts { boxes: true, ..p }), Step::FirstBox);
        assert_eq!(step(Focus::Tree, true, &p), Step::Network(1));
        assert_eq!(step(Focus::Tree, true, &Parts { boxes: true, ..p }), Step::Network(1));
        let p = Parts { network: 0, ..p };
        assert_eq!(step(Focus::Tree, true, &p), Step::Device(1));
        assert_eq!(step(Focus::Tree, true, &Parts { devices: 0, ..p }), Step::Bookmark(1));
        assert_eq!(step(Focus::Tree, true, &Parts { devices: 0, bookmarks: 0, ..p }), Step::Grid);
    }

    /// Tab goes once round the window and back to the grid, Shift+Tab the same way in reverse:
    /// each bookmark, device and network folder once, the tree once.
    #[test]
    fn once_round_the_window() {
        // From the last item of the grid going ahead, from the first going back.
        let round = |back: bool| {
            let p = Parts { selected: if back { 0 } else { 4 }, ..parts() };
            let (mut at, mut seen) = (Focus::Grid, Vec::new());
            loop {
                at = match step(at, back, &p) {
                    Step::Bookmark(i) => Focus::Bookmarks(i),
                    Step::Device(i) => Focus::Devices(i),
                    Step::Network(i) => Focus::Network(i),
                    Step::Tree => Focus::Tree,
                    Step::Grid => return seen,
                    other => panic!("{other:?} going round"),
                };
                seen.push(at);
                assert!(seen.len() <= 7, "round and round: {seen:?}");
            }
        };
        let ahead = vec![Focus::Bookmarks(0), Focus::Bookmarks(1), Focus::Devices(0), Focus::Devices(1), Focus::Network(0), Focus::Network(1), Focus::Tree];
        assert_eq!(round(false), ahead);
        assert_eq!(round(true), ahead.into_iter().rev().collect::<Vec<_>>());
    }

    /// #386: in the app, with many folders in the tree and one in the middle open, Tab leaves
    /// the tree for the grid in one press and Shift+Tab for the part before it; Tab or Shift+Tab
    /// back into the tree finds the same folder open, as before.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn tab_leaves_the_tree_in_one_press() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        use eframe::egui::{Key, Modifiers};
        if own_folder("tab_order::tests::tab_leaves_the_tree_in_one_press") {
            return;
        }
        const N: usize = 60;
        let root = folder("tab-tree", &["a.png"]);
        for i in 0..N {
            std::fs::create_dir(root.join(format!("d{i:02}"))).unwrap();
            std::fs::write(root.join(format!("d{i:02}/x.png")), std::fs::read(root.join("a.png")).unwrap()).unwrap();
        }
        let mut h = Harness::new(&root);
        let here = h.app.dir.clone();
        let middle = format!("{here}d30/");
        h.until(|app| app.tree_rows.iter().filter(|(_, d)| d.starts_with(&here)).count() > N, "the subfolders rows of the tree");
        h.app.set_dir(middle.clone());
        h.until(|app| app.tree_rows.iter().any(|(_, d)| *d == middle) && app.items() > 0, "the middle folder open");
        h.app.focus = Focus::Tree;
        h.key(Key::Tab);
        assert_eq!((h.app.focus, h.app.dir.as_str()), (Focus::Grid, middle.as_str()), "Tab in the tree");
        assert!(h.app.cursor && h.app.selected == 0, "the first item of the grid");
        // Back into the tree from the first item.
        h.key_with(Key::Tab, Modifiers::SHIFT);
        assert_eq!((h.app.focus, h.app.dir.as_str()), (Focus::Tree, middle.as_str()), "Shift+Tab from the first item");
        let (nnet, ndev, nbm) = (h.app.network_rows().len(), h.app.external().len(), h.app.settings.bookmarks.len());
        let before = match (nnet, ndev, nbm) {
            (0, 0, 0) => Focus::Grid,
            (0, 0, _) => Focus::Bookmarks(nbm - 1),
            (0, _, _) => Focus::Devices(ndev - 1),
            _ => Focus::Network(nnet - 1),
        };
        h.key_with(Key::Tab, Modifiers::SHIFT);
        assert_eq!((h.app.focus, h.app.dir.as_str()), (before, middle.as_str()), "Shift+Tab in the tree");
        // Tab from there (in the grid, from its last item) goes into the tree, on the same folder.
        (h.app.cursor, h.app.selected) = (true, h.app.items() - 1);
        h.key(Key::Tab);
        assert_eq!((h.app.focus, h.app.dir.as_str()), (Focus::Tree, middle.as_str()), "Tab into the tree");
    }

    /// The devices one by one, then the network folders (without, the tree); backwards to the last
    /// bookmark (without, the grid).
    #[test]
    fn the_devices_one_by_one() {
        let p = parts();
        assert_eq!(step(Focus::Devices(0), false, &p), Step::Device(1));
        assert_eq!(step(Focus::Devices(1), false, &p), Step::Network(0));
        assert_eq!(step(Focus::Devices(1), false, &Parts { network: 0, ..p }), Step::Tree);
        assert_eq!(step(Focus::Devices(1), true, &p), Step::Device(0));
        assert_eq!(step(Focus::Devices(0), true, &p), Step::Bookmark(1));
        assert_eq!(step(Focus::Devices(0), true, &Parts { bookmarks: 0, ..p }), Step::Grid);
        // Audit 30/12 N30.4: on a device unplugged meanwhile, the last one left; with none, on.
        assert_eq!(step(Focus::Devices(5), true, &p), Step::Device(1));
        assert_eq!(step(Focus::Devices(5), true, &Parts { devices: 0, ..p }), Step::Bookmark(1));
    }

    /// Audit 30/12 N30.3 (D488): Tab and Shift+Tab into the tree with a folder open that is not one of its rows
    /// (a share of the network) give it the keyboard and open nothing; an arrow then goes to its rows. N30.4: the keyboard on a
    /// device that went away does not stay on nothing.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn tab_into_the_tree_opens_nothing() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        use eframe::egui::{Key, Modifiers};
        if own_folder("tab_order::tests::tab_into_the_tree_opens_nothing") {
            return;
        }
        crate::devices::UNWATCHED.store(true, std::sync::atomic::Ordering::Relaxed);
        let root = folder("tab-share", &["a.png"]);
        let mut h = Harness::new(&root);
        let dir = h.app.dir.clone();
        h.app.shares.network = vec![crate::network::Share { name: "Made-up share".into(), path: format!("{}/", root.display()), unc: None }];
        h.until(|a| !a.tree_rows.is_empty() && !a.tree_rows.iter().any(|(_, d)| *d == a.dir), "the share not among the rows of the tree");
        for (from, with) in [(Focus::Network(0), Modifiers::NONE), (Focus::Grid, Modifiers::SHIFT)] {
            (h.app.focus, h.app.cursor, h.app.selected) = (from, true, 0);
            h.key_with(Key::Tab, with);
            assert_eq!((h.app.focus, h.app.dir.as_str()), (Focus::Tree, dir.as_str()), "from {from:?}");
        }
        h.key(Key::ArrowDown);
        assert!(h.app.dir != dir && h.app.tree_rows.iter().any(|(_, d)| *d == h.app.dir), "{:?}", h.app.dir);
        // Those of this computer, read at the start, away.
        h.app.devices.clear();
        h.app.focus = Focus::Devices(5);
        h.frame(Vec::new());
        assert_eq!(h.app.focus, Focus::Grid);
    }

    /// #429: the network folders one by one, after the devices, then the tree; backwards to the
    /// last device, the last bookmark or the grid.
    #[test]
    fn the_network_one_by_one() {
        let p = parts();
        assert_eq!(step(Focus::Network(0), false, &p), Step::Network(1));
        assert_eq!(step(Focus::Network(1), false, &p), Step::Tree);
        assert_eq!(step(Focus::Network(1), true, &p), Step::Network(0));
        assert_eq!(step(Focus::Network(0), true, &p), Step::Device(1));
        assert_eq!(step(Focus::Network(0), true, &Parts { devices: 0, ..p }), Step::Bookmark(1));
        assert_eq!(step(Focus::Network(0), true, &Parts { devices: 0, bookmarks: 0, ..p }), Step::Grid);
        // On a row gone meanwhile: the last one left.
        assert_eq!(step(Focus::Network(5), true, &p), Step::Network(1));
        assert_eq!(step(Focus::Network(5), false, &p), Step::Tree);
    }
}
