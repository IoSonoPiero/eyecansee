//! The layout of the Keys list (TK, Piero 5/12): its groups, each with its title and a line
//! under it and the rows in alternating stripes, in as few columns side by side as let every row
//! be seen above the status bar. A list shown while the pointer is on the button cannot be
//! scrolled: the texts are broken into lines only when the columns would not fit in the width
//! otherwise, and only what fits in no way scrolls. `split` and `fit` work without egui.

use std::sync::Arc;

use eframe::egui::{self, Color32, FontFamily, FontId, Galley, Sense, Ui, Vec2, pos2, vec2};

/// A group of the list: its title (none in a list without groups) and its rows (the keys, what
/// they do). `whole`: kept in one column, as the grid's groups and "Now"; one that is not goes
/// on in the next column where the room is low, its title staying with its first row (a screen's
/// own list under "Now", AD of 6/12).
pub(crate) struct Group {
    pub(crate) title: Option<String>,
    pub(crate) rows: Vec<(String, String)>,
    pub(crate) whole: bool,
}

/// Between the keys and what they do.
const KEYS_GAP: f32 = 18.0;
/// Between two columns.
const COLUMN_GAP: f32 = 36.0;
/// Above and below the text of a row, inside its stripe; left of the keys, right of what they do.
const ROW_PAD: Vec2 = vec2(6.0, 3.0);
/// Above a group's title, unless it is the first of its column.
const GROUP_GAP: f32 = 12.0;
/// Under a title: its line, with the room around it.
const TITLE_LINE: f32 = 8.0;
/// The widths the texts are broken at (the keys, what they do), tried one after the other: none
/// first.
const WRAPS: [(f32, f32); 3] = [(f32::INFINITY, f32::INFINITY), (220.0, 320.0), (160.0, 240.0)];

/// The size of a block of the list (a whole group, or a row of a list that is not kept whole):
/// its height, the room above it when it is not the first of a column, the widest keys and the
/// widest "what they do" in it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Size {
    pub(crate) high: f32,
    pub(crate) gap: f32,
    pub(crate) keys: f32,
    pub(crate) what: f32,
}

/// The height of the blocks `sizes` one under the other in a column.
fn column_high(sizes: &[Size]) -> f32 {
    sizes.iter().enumerate().map(|(i, s)| s.high + if i > 0 { s.gap } else { 0.0 }).sum()
}

/// The width of the blocks `sizes` in a column: the widest keys, the gap, the widest text.
fn column_wide(sizes: &[Size]) -> f32 {
    let keys = sizes.iter().map(|s| s.keys).fold(0.0, f32::max);
    let what = sizes.iter().map(|s| s.what).fold(0.0, f32::max);
    keys + KEYS_GAP + what + 2.0 * ROW_PAD.x
}

/// The size of the columns starting at the blocks `starts`: all of them side by side, and the
/// tallest.
pub(crate) fn columns_size(sizes: &[Size], starts: &[usize]) -> Vec2 {
    let ends = starts.iter().skip(1).copied().chain(std::iter::once(sizes.len()));
    let columns: Vec<&[Size]> = starts.iter().zip(ends).map(|(&a, b)| &sizes[a..b]).collect();
    let wide = columns.iter().map(|c| column_wide(c)).sum::<f32>() + COLUMN_GAP * columns.len().saturating_sub(1) as f32;
    vec2(wide, columns.iter().map(|c| column_high(c)).fold(0.0, f32::max))
}

/// The list in `n` columns of whole blocks, in their order, the tallest column as low as can be:
/// the first block of each column. Fewer columns than `n` when there are fewer blocks. On a tie
/// the earlier columns take fewer blocks.
pub(crate) fn split(sizes: &[Size], n: usize) -> Vec<usize> {
    let m = sizes.len();
    let n = n.clamp(1, m.max(1));
    if m <= 1 {
        return vec![0];
    }
    // best[k][i]: the tallest column of the blocks from i on in k columns, at its lowest; next:
    // where the first of those columns ends.
    let mut best = vec![vec![f32::INFINITY; m + 1]; n + 1];
    let mut next = vec![vec![m; m + 1]; n + 1];
    best[0][m] = 0.0;
    for k in 1..=n {
        for i in (0..m).rev() {
            for j in i + 1..=m {
                let high = column_high(&sizes[i..j]).max(best[k - 1][j]);
                if high < best[k][i] - 0.01 {
                    (best[k][i], next[k][i]) = (high, j);
                }
            }
        }
    }
    // As many columns as there are blocks at most: the fewest that reach the lowest.
    let k = (1..=n).min_by(|a, b| best[*a][0].total_cmp(&best[*b][0])).unwrap_or(1);
    let (mut starts, mut i) = (Vec::new(), 0);
    for k in (1..=k).rev() {
        if i >= m {
            break;
        }
        starts.push(i);
        i = next[k][i];
    }
    starts
}

/// The columns for blocks of `sizes` in `room`: `prefer` of them (two for the grid's groups,
/// Piero 5/12) or more, as few as let every row be seen; `None` when that many do not fit in the
/// width (more would be wider still) or no number lets every row be seen.
pub(crate) fn fit(sizes: &[Size], room: Vec2, prefer: usize) -> Option<Vec<usize>> {
    let most = sizes.len().max(1);
    for n in prefer.clamp(1, most)..=most {
        let starts = split(sizes, n);
        let size = columns_size(sizes, &starts);
        if size.x > room.x {
            return None;
        }
        if size.y <= room.y {
            return Some(starts);
        }
    }
    None
}

/// A block of the list as measured: a whole group, or a row of a list that is not kept whole
/// (the first one with the list's title, if it has one).
struct Block {
    title: Option<Arc<Galley>>,
    rows: Vec<(Arc<Galley>, Arc<Galley>)>,
}

impl Block {
    fn size(&self) -> Size {
        let title = self.title.as_ref().map_or(0.0, |t| t.size().y + TITLE_LINE);
        let rows: f32 = self.rows.iter().map(|(k, w)| row_high(k, w)).sum();
        let keys = self.rows.iter().map(|(k, _)| k.size().x).fold(0.0, f32::max);
        let what = self.rows.iter().map(|(_, w)| w.size().x).fold(0.0, f32::max);
        Size { high: title + rows, gap: if self.title.is_some() { GROUP_GAP } else { 0.0 }, keys, what }
    }
}

/// The height of a row: its taller text and the room above and below it.
fn row_high(keys: &Galley, what: &Galley) -> f32 {
    keys.size().y.max(what.size().y) + 2.0 * ROW_PAD.y
}

/// The blocks of `groups` with their texts broken at `wrap` (the keys, what they do): one for
/// each whole group, one for each row of the others (the title, if any, with the first row).
fn blocks(ui: &Ui, groups: &[Group], wrap: (f32, f32)) -> Vec<Block> {
    let body = egui::TextStyle::Body.resolve(ui.style());
    let bold = FontId::new(body.size, FontFamily::Name(crate::BOLD.into()));
    let v = ui.visuals();
    let text = |s: &str, font: &FontId, color: Color32, width: f32| ui.painter().layout(s.to_string(), font.clone(), color, width);
    let row = |(k, w): &(String, String)| (text(k, &body, v.strong_text_color(), wrap.0), text(w, &body, v.text_color(), wrap.1));
    let mut out = Vec::new();
    for g in groups {
        let mut title = g.title.as_ref().map(|t| text(t, &bold, crate::theme::accent(v), f32::INFINITY));
        if g.whole {
            out.push(Block { title, rows: g.rows.iter().map(row).collect() });
        } else {
            out.extend(g.rows.iter().map(|r| Block { title: title.take(), rows: vec![row(r)] }));
        }
    }
    out
}

/// The list as it will be drawn: its blocks measured and the first block of each column.
pub(crate) struct Laid {
    blocks: Vec<Block>,
    sizes: Vec<Size>,
    starts: Vec<usize>,
}

impl Laid {
    /// Its size, every column whole.
    pub(crate) fn size(&self) -> Vec2 {
        columns_size(&self.sizes, &self.starts)
    }
}

/// The list laid out for `room`: in `prefer` columns or more, its texts whole if they fit, else
/// broken narrower; when nothing lets every row be seen, in one column (the scroll around it
/// takes the rest).
pub(crate) fn lay(ui: &Ui, groups: &[Group], room: Vec2, prefer: usize) -> Laid {
    for prefer in [prefer, 1] {
        for wrap in WRAPS {
            let blocks = blocks(ui, groups, wrap);
            let sizes: Vec<Size> = blocks.iter().map(Block::size).collect();
            if let Some(starts) = fit(&sizes, room, prefer) {
                return Laid { blocks, sizes, starts };
            }
        }
    }
    // One column, as narrow as needed to stay in the width.
    let narrow = |wrap: &(f32, f32)| columns_size(&blocks(ui, groups, *wrap).iter().map(Block::size).collect::<Vec<_>>(), &[0]).x <= room.x;
    let wrap = WRAPS.into_iter().find(narrow).unwrap_or(WRAPS[WRAPS.len() - 1]);
    let blocks = blocks(ui, groups, wrap);
    let sizes = blocks.iter().map(Block::size).collect();
    Laid { blocks, sizes, starts: vec![0] }
}

/// The list drawn, its columns side by side.
pub(crate) fn draw(ui: &mut Ui, list: &Laid) {
    let (laid, sizes, starts) = (&list.blocks, &list.sizes, &list.starts);
    let ends: Vec<usize> = starts.iter().skip(1).copied().chain(std::iter::once(laid.len())).collect();
    ui.spacing_mut().item_spacing = Vec2::ZERO;
    ui.horizontal_top(|ui| {
        for (c, (&a, &b)) in starts.iter().zip(&ends).enumerate() {
            if c > 0 {
                ui.add_space(COLUMN_GAP);
            }
            let keys = sizes[a..b].iter().map(|s| s.keys).fold(0.0, f32::max);
            let wide = column_wide(&sizes[a..b]);
            ui.vertical(|ui| {
                let mut stripe = 0;
                for (i, block) in laid[a..b].iter().enumerate() {
                    if i > 0 {
                        ui.add_space(sizes[a + i].gap);
                    }
                    if let Some(title) = &block.title {
                        draw_title(ui, title, wide);
                        stripe = 0;
                    }
                    for (k, w) in &block.rows {
                        draw_row(ui, (k, w), keys, wide, stripe % 2 == 0);
                        stripe += 1;
                    }
                }
            });
        }
    });
}

/// A group's title with its line under it, `wide` long.
fn draw_title(ui: &mut Ui, title: &Arc<Galley>, wide: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(wide, title.size().y + TITLE_LINE), Sense::hover());
    ui.painter().galley(rect.min, title.clone(), Color32::PLACEHOLDER);
    let y = rect.min.y + title.size().y + TITLE_LINE / 2.0;
    ui.painter().hline(rect.x_range(), y, ui.visuals().widgets.noninteractive.bg_stroke);
}

/// A row, `wide` long: the keys, then at `keys` from its start what they do; on a stripe when
/// `striped`.
fn draw_row(ui: &mut Ui, (k, w): (&Arc<Galley>, &Arc<Galley>), keys: f32, wide: f32, striped: bool) {
    let (rect, _) = ui.allocate_exact_size(vec2(wide, row_high(k, w)), Sense::hover());
    if striped {
        ui.painter().rect_filled(rect, 2.0, ui.visuals().faint_bg_color);
    }
    let top = rect.min + ROW_PAD;
    ui.painter().galley(top, k.clone(), Color32::PLACEHOLDER);
    ui.painter().galley(pos2(top.x + keys + KEYS_GAP, top.y), w.clone(), Color32::PLACEHOLDER);
}

#[cfg(test)]
mod tests {
    use super::{Size, columns_size, fit, split};
    use eframe::egui::vec2;

    fn group(rows: usize) -> Size {
        Size { high: 20.0 + 26.0 * rows as f32, gap: 12.0, keys: 200.0, what: 300.0 }
    }

    /// The grid's five groups (Piero, 5/12): in two columns, Moving and Selecting on the left,
    /// Files, Images and Other on the right; the tallest column as low as can be.
    #[test]
    fn the_grid_in_two_columns() {
        let sizes = [group(5), group(5), group(7), group(5), group(5)];
        assert_eq!(split(&sizes, 2), [0, 2]);
        assert_eq!(split(&sizes, 1), [0]);
        assert_eq!(split(&sizes, 3), [0, 2, 3]);
        // Never more columns than blocks, never an empty one.
        assert_eq!(split(&sizes[..1], 3), [0]);
        assert_eq!(split(&[], 2), [0]);
        let two = columns_size(&sizes, &[0, 2]);
        assert_eq!(two.y, 3.0 * 20.0 + 17.0 * 26.0 + 2.0 * 12.0);
        assert_eq!(two.x, 2.0 * (200.0 + 18.0 + 300.0 + 12.0) + 36.0);
    }

    /// The columns for a room: the two preferred when they fit, more when two are too low, none
    /// when they do not fit in the width; one when it is preferred and every row is seen.
    #[test]
    fn columns_for_the_room() {
        let sizes = [group(5), group(5), group(7), group(5), group(5)];
        let wide = 4000.0;
        assert_eq!(fit(&sizes, vec2(wide, 1000.0), 2), Some(vec![0, 2]));
        assert_eq!(fit(&sizes, vec2(wide, 1000.0), 1), Some(vec![0]));
        assert_eq!(fit(&sizes, vec2(wide, 400.0), 2), Some(vec![0, 2, 3]));
        assert_eq!(fit(&sizes, vec2(1000.0, 1000.0), 2), None);
        assert_eq!(fit(&sizes, vec2(wide, 100.0), 2), None);
        // A list without groups: one block a row, in columns only when one is too low.
        let rows = vec![Size { high: 26.0, gap: 0.0, keys: 100.0, what: 200.0 }; 30];
        assert_eq!(fit(&rows, vec2(wide, 800.0), 1), Some(vec![0]));
        assert_eq!(fit(&rows, vec2(wide, 400.0), 1), Some(vec![0, 15]));
    }
}
