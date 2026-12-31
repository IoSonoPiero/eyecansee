//! Keys of the thumbnail grid: arrows, Home, End, Enter, Backspace, Ctrl+A, and the range marked
//! with Shift. Moved out of `grid.rs`, which was past 800 lines (#350).

use eframe::egui::{self, Key};

use crate::App;
use crate::viewer::presses;

impl App {
    /// Marks the items from `anchor` to `i` (Shift+click, Shift+arrows), and only those.
    pub(crate) fn mark_range(&mut self, i: usize) {
        let (a, b) = (self.anchor.min(i), self.anchor.max(i));
        self.marked = (a..=b).filter_map(|k| self.item_path(k)).collect();
    }

    /// Arrows, Home, End, Enter, Backspace, Ctrl+A, Esc. They work on positions in the grid, the ".."
    /// cell (`up` = 1) included; Home goes to the first item, the ".." cell is reached with the
    /// arrows. With Shift they mark from the anchor, without it they clear the marks.
    pub(crate) fn grid_keys(&mut self, ctx: &egui::Context, cols: usize, n: usize, up: usize) {
        if field_keys(ctx) {
            return;
        }
        self.name_keys(ctx);
        // The third Esc: after the box of the letters and the filter, the copy (#384).
        self.clip_esc(ctx);
        self.take_out_key(ctx);
        let total = n + up;
        let pos = match (self.cursor, self.up_selected) {
            (true, _) if n > 0 => Some(self.selected.min(n - 1) + up),
            (false, true) if up == 1 => Some(0),
            _ => None,
        };
        let (mut enter, mut back, mut shift, mut all) = (false, false, false, false);
        let to = ctx.input(|i| {
            // Ctrl and Shift as they were at the press (`presses`).
            shift = MOVES.iter().find_map(|&key| presses(i, key).next()).is_some_and(|m| m.shift);
            all = presses(i, Key::A).any(|m| m.command);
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

impl App {
    /// While the grid turns over a listing it does not show (`list_hidden`): Backspace still goes
    /// up, which ends the wait, and Esc still takes the copy out; the keys on the items do nothing.
    pub(crate) fn hidden_keys(&mut self, ctx: &egui::Context) {
        // As `grid_keys`: with the tree in front its own keys go up (`tree_keys`).
        if !self.list_hidden() || self.focus != crate::Focus::Grid || field_keys(ctx) {
            return;
        }
        self.clip_esc(ctx);
        if ctx.input(|i| i.key_pressed(Key::Backspace)) {
            // After the frame, as from the grid's keys (`Act::Up`).
            self.act = Some(crate::actions::Act::Up);
        }
    }

    /// Esc with the keyboard in the panel on the left, before the grid is drawn: as the Keys list
    /// says, the filter first, then everything out of the copy (`clip_esc`). It did nothing there,
    /// read by the grid's keys alone (TPAN). The box of the letters is only the grid's (`jump_box`).
    pub(crate) fn panel_esc(&mut self, ctx: &egui::Context) {
        if self.focus == crate::Focus::Grid || field_keys(ctx) {
            return;
        }
        if self.names.filter.is_none() {
            self.clip_esc(ctx);
        } else if self.esc_free(ctx) {
            ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape));
            self.close_filter();
        }
    }
}

/// Before the frame: whether a field or a button has the keyboard, for `field_keys`.
pub(crate) fn note_field(ctx: &egui::Context) {
    let had = ctx.egui_wants_keyboard_input();
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique(HAD_FIELD), had));
}

const HAD_FIELD: &str = "a field had the keyboard";

/// The keys of this frame are a field's: it has the keyboard, or had it until this Esc, at which
/// egui takes it away before the frame. Left to the grid, the Esc that leaves the address bar or
/// the filter's field took everything out of the copy too (TPAN).
fn field_keys(ctx: &egui::Context) -> bool {
    let had = || ctx.data(|d| d.get_temp(egui::Id::unique(HAD_FIELD))).unwrap_or(false);
    ctx.egui_wants_keyboard_input() || (had() && ctx.input(|i| i.key_pressed(Key::Escape)))
}

/// The keys `moved` reads.
const MOVES: [Key; 6] = [Key::ArrowRight, Key::ArrowLeft, Key::ArrowDown, Key::ArrowUp, Key::Home, Key::End];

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

#[cfg(test)]
mod tests {
    use super::*;

    /// `moved` with the keys `keys` pressed in one frame.
    fn after(pos: Option<usize>, keys: &[Key], cols: usize, total: usize, up: usize) -> Option<usize> {
        moved(pos, |k| keys.contains(&k), cols, total, up)
    }

    /// Audit 1.16: the arrows in the grid, 4 cells to a row, the ".." cell first and ten items
    /// (positions 1 to 10). As the grid moves today: Up in the first row and Left on the first
    /// item reach the ".." cell, Down in the last row but one goes to the last item.
    #[test]
    fn arrows_in_the_grid() {
        let go = |pos, keys: &[Key]| after(pos, keys, 4, 11, 1);
        assert_eq!(go(Some(6), &[Key::ArrowRight]), Some(7));
        assert_eq!(go(Some(6), &[Key::ArrowLeft]), Some(5));
        assert_eq!(go(Some(6), &[Key::ArrowDown]), Some(10));
        assert_eq!(go(Some(6), &[Key::ArrowUp]), Some(2));
        assert_eq!(go(Some(6), &[]), Some(6), "no key, no move");
        assert_eq!(go(Some(1), &[Key::ArrowLeft]), Some(0), "the first item, then the \"..\" cell");
        assert_eq!(go(Some(2), &[Key::ArrowUp]), Some(0), "the first row: the \"..\" cell");
        assert_eq!(go(Some(0), &[Key::ArrowLeft]), Some(0));
        assert_eq!(go(Some(0), &[Key::ArrowUp]), Some(0));
        assert_eq!(go(Some(0), &[Key::ArrowRight]), Some(1));
        assert_eq!(go(Some(9), &[Key::ArrowDown]), Some(10), "no cell under it: the last item");
        assert_eq!(go(Some(10), &[Key::ArrowRight]), Some(10));
        assert_eq!(go(Some(10), &[Key::ArrowDown]), Some(10));
        // Home and End: the first item (not the ".." cell) and the last.
        assert_eq!(go(Some(6), &[Key::Home]), Some(1));
        assert_eq!(go(Some(0), &[Key::Home]), Some(1));
        assert_eq!(go(Some(6), &[Key::End]), Some(10));
        // Keys pressed in the same frame add up; End after Home.
        assert_eq!(go(Some(1), &[Key::ArrowRight, Key::ArrowDown]), Some(6));
        assert_eq!(go(Some(6), &[Key::End, Key::Home]), Some(10));
        assert_eq!(go(Some(6), &[Key::ArrowRight, Key::Home]), Some(1));
    }

    /// Audit 1.16: with no selection shown, any arrow goes to the first item (the ".." cell is
    /// reached from there); nothing pressed, nothing shown. At the root there is no ".." cell, and
    /// in an empty folder the ".." cell is the only one.
    #[test]
    fn arrows_with_no_selection_and_small_grids() {
        for key in [Key::ArrowRight, Key::ArrowLeft, Key::ArrowDown, Key::ArrowUp, Key::Home] {
            assert_eq!(after(None, &[key], 4, 11, 1), Some(1), "{key:?}");
            assert_eq!(after(None, &[key], 4, 10, 0), Some(0), "{key:?} at the root");
            assert_eq!(after(None, &[key], 4, 1, 1), Some(0), "{key:?} in an empty folder");
        }
        assert_eq!(after(None, &[], 4, 11, 1), None);
        assert_eq!(after(None, &[Key::End], 4, 11, 1), Some(10));
        assert_eq!(after(None, &[Key::ArrowRight, Key::ArrowDown], 4, 11, 1), Some(5), "the first arrow to the first item, the next one from there");
        // One column: Down and Up are one item.
        assert_eq!(after(Some(3), &[Key::ArrowDown], 1, 11, 1), Some(4));
        assert_eq!(after(Some(3), &[Key::ArrowUp], 1, 11, 1), Some(2));
        // A single item at the root.
        assert_eq!(after(Some(0), &[Key::ArrowRight, Key::ArrowDown, Key::End], 4, 1, 0), Some(0));
    }
}
