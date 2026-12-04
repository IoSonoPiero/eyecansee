//! Keys of the thumbnail grid: arrows, Home, End, Enter, Backspace, Ctrl+A, and the range marked
//! with Shift. Moved out of `grid.rs`, which was past 800 lines (#350).

use eframe::egui::{self, Key};

use crate::App;

impl App {
    /// Marks the items from `anchor` to `i` (Shift+click, Shift+arrows), and only those.
    pub(crate) fn mark_range(&mut self, i: usize) {
        let (a, b) = (self.anchor.min(i), self.anchor.max(i));
        self.marked = (a..=b).filter_map(|k| self.item_path(k)).collect();
    }

    /// Arrows, Home, End, Enter, Backspace, Ctrl+A. They work on positions in the grid, the ".."
    /// cell (`up` = 1) included; Home goes to the first item, the ".." cell is reached with the
    /// arrows. With Shift they mark from the anchor, without it they clear the marks.
    pub(crate) fn grid_keys(&mut self, ctx: &egui::Context, cols: usize, n: usize, up: usize) {
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        self.name_keys(ctx);
        self.undo_files_key(ctx);
        let total = n + up;
        let pos = match (self.cursor, self.up_selected) {
            (true, _) if n > 0 => Some(self.selected.min(n - 1) + up),
            (false, true) if up == 1 => Some(0),
            _ => None,
        };
        let (mut enter, mut back, mut shift, mut all) = (false, false, false, false);
        let to = ctx.input(|i| {
            shift = i.modifiers.shift;
            all = i.modifiers.command && i.key_pressed(Key::A);
            enter = i.key_pressed(Key::Enter) && pos.is_some();
            back = i.key_pressed(Key::Backspace);
            moved(pos, |key| i.key_pressed(key), cols, total, up)
        });
        if to != pos
            && let Some(p) = to
        {
            self.up_selected = p < up;
            self.cursor = p >= up;
            self.selected = p.saturating_sub(up);
            self.scroll_to_selected = true;
            // The scroll happens in the next frame: asked now, or it waited for the mouse to move
            // (seen on Windows: arrows took the selection out of sight).
            ctx.request_repaint();
            match shift && self.cursor {
                true => self.mark_range(self.selected),
                false => {
                    self.marked.clear();
                    self.anchor = self.selected;
                }
            }
        }
        if all {
            self.select_all();
        }
        if enter && pos == Some(0) && up == 1 {
            self.go_up();
        } else if enter {
            self.open_selected();
        } else if back {
            self.go_up();
        }
    }
}

/// Where the arrows, Home and End pressed in a frame (`pressed`) take the position `pos` in a grid
/// of `total` cells (at least one), `cols` to a row, the ".." cell first when `up` is 1. `pos` as
/// it is when no key moves (`None`: no selection shown).
fn moved(pos: Option<usize>, pressed: impl Fn(Key) -> bool, cols: usize, total: usize, up: usize) -> Option<usize> {
    // With no selection shown, every movement starts from the first item.
    let first = up.min(total - 1);
    let mut to = pos;
    for (key, step) in [(Key::ArrowRight, 1), (Key::ArrowLeft, -1), (Key::ArrowDown, cols as isize), (Key::ArrowUp, -(cols as isize))] {
        if pressed(key) {
            to = Some(to.map_or(first, |p| p.saturating_add_signed(step).min(total - 1)));
        }
    }
    if pressed(Key::Home) {
        to = Some(first);
    }
    if pressed(Key::End) {
        to = Some(total - 1);
    }
    to
}

