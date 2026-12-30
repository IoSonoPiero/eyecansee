//! The keys of the Devices block and of the folder tree of the left panel (`tree`).

use eframe::egui::{self, Key, collapsing_header::CollapsingState};

use crate::App;
use crate::source;
use crate::tree::Focus;

impl App {
    /// The row (`tree_rows`) of the device `i` of the Devices block, if it is a tree: the one in use.
    pub(crate) fn device_node(&self, i: usize) -> Option<usize> {
        let d = self.devices.iter().filter(|d| !d.internal).nth(i)?;
        let dir = if d.path == self.base { "" } else { d.path.trim_start_matches('/') };
        self.tree_rows.get(..self.tree_split)?.iter().position(|(_, r)| r == dir)
    }

    /// In the Devices block: up and down change the highlighted device, Enter opens it.
    pub(crate) fn devices_keys(&mut self, ctx: &egui::Context, i: usize) {
        let external = self.external();
        // On a row gone meanwhile (a disk taken away): the last one left.
        if i >= external.len() {
            self.focus = external.len().checked_sub(1).map_or(Focus::Grid, Focus::Devices);
            return;
        }
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        let (down, up, enter, right, left) = ctx.input(|k| {
            let p = |key| k.key_pressed(key);
            (p(Key::ArrowDown), p(Key::ArrowUp), p(Key::Enter), p(Key::ArrowRight), p(Key::ArrowLeft))
        });
        let node = self.device_node(i).and_then(|at| Some((at, CollapsingState::load(ctx, self.tree_rows[at].0)?)));
        let open = node.as_ref().is_some_and(|(_, s)| s.is_open());
        // Right and left open and close it.
        if (right || left) && let Some((_, mut state)) = node {
            state.set_open(right);
            state.store(ctx);
        } else if down && open && let Some((at, _)) = node {
            // Open: down enters its first folder and the arrows move to the tree.
            let (_, dir) = &self.tree_rows[at];
            if let Some((_, child)) = self.tree_rows.get(at + 1).filter(|(_, c)| c.starts_with(dir.as_str()) && c != dir) {
                let child = child.clone();
                self.focus = Focus::Tree;
                self.set_dir(child);
            }
        } else if down && i + 1 < external.len() {
            self.focus = Focus::Devices(i + 1);
            self.scroll_to_device = true;
        } else if up && i > 0 {
            self.focus = Focus::Devices(i - 1);
            self.scroll_to_device = true;
        } else if enter && let Some(d) = external.get(i) {
            self.open_device(ctx, d);
        }
    }

    /// Arrows in the tree: down and up move to the next or previous node; right opens the node,
    /// or if it is already open goes to the first subfolder; left closes it, or if closed goes up.
    pub(crate) fn tree_keys(&mut self, ctx: &egui::Context) {
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        let (down, up, right, left, back) = ctx.input(|i| {
            let k = |key| i.key_pressed(key);
            (k(Key::ArrowDown), k(Key::ArrowUp), k(Key::ArrowRight), k(Key::ArrowLeft), k(Key::Backspace))
        });
        if back {
            self.go_up();
            return;
        }
        let Some(at) = self.tree_rows.iter().position(|(_, d)| *d == self.dir) else {
            // The open folder has no row (a share of the network): the arrows start from the nearest one
            // it is in, else from the first of the tree.
            let first = if self.tree_split < self.tree_rows.len() { self.tree_split } else { 0 };
            let holds = |d: &str| !d.is_empty() && self.dir.starts_with(d);
            let near = self.tree_rows[first..].iter().filter(|(_, d)| holds(d)).max_by_key(|(_, d)| d.len());
            if (down || up) && let Some((_, d)) = near.or_else(|| self.tree_rows.get(first)) {
                self.set_dir(d.clone());
            }
            return;
        };
        let (id, dir) = self.tree_rows[at].clone();
        let mut state = CollapsingState::load(ctx, id);
        let open = state.as_ref().is_some_and(|s| s.is_open());
        let next = self.tree_rows.get(at + 1).map(|(_, d)| d.clone());
        let target = if down {
            next
        } else if up {
            at.checked_sub(1).map(|i| self.tree_rows[i].1.clone())
        } else if right && !open {
            if let Some(s) = &mut state {
                s.set_open(true);
            }
            None
        } else if right {
            next.filter(|d| d.starts_with(&dir) && *d != dir)
        } else if left && open {
            if let Some(s) = &mut state {
                s.set_open(false);
            }
            None
        } else if left {
            let parent = source::parent(&dir);
            (!dir.is_empty() && self.tree_rows.iter().any(|(_, d)| *d == parent)).then_some(parent)
        } else {
            None
        };
        if let Some(s) = state {
            s.store(ctx);
        }
        if let Some(d) = target {
            self.set_dir(d);
        }
    }
}
