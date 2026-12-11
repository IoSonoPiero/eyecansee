//! The strip of page thumbnails at the left of a PDF's pages (PDF36, #396; an idea of GNOME's
//! Document Viewer, the code ours), without egui: the size of each thumbnail and where it is in
//! the strip, those in sight, how the strip follows the page shown,
//! which thumbnails to have drawn and in what order, at what size, and which to let go past the
//! memory they may take. Drawn by `pdf_strip_view`.
//!
//! Sizes are in screen points, from the top of the strip's content.

use std::ops::Range;

/// The strip's width, in screen points: the thumbnails' box and the room at their sides.
pub(crate) const WIDTH: f32 = 156.0;
/// The box a thumbnail fits in, keeping the page's shape: an A4 page is 102 × 144, a US Letter
/// one 111 × 144, a landscape one as wide as the box.
pub(crate) const BOX: [f32; 2] = [112.0, 144.0];
/// The room above a thumbnail, in its row.
pub(crate) const ABOVE: f32 = 10.0;
/// The room for the number under a thumbnail.
pub(crate) const NUMBER: f32 = 20.0;
/// The room under the number, in its row.
pub(crate) const BELOW: f32 = 6.0;
/// The thumbnails drawn ahead, before and after those in sight, so that scrolling a little shows
/// them at once.
const AHEAD: usize = 3;
/// The memory the thumbnails drawn of a PDF may take: about 120 of A4 on a screen of 2 pixels per
/// point (102 × 144 points, 230 KB each), 480 on one of 1. Past it the farthest from those in
/// sight go, to be drawn again when they come back in sight.
pub(crate) const MEMORY: usize = 32 << 20;
/// The long side of a thumbnail drawn is a multiple of this, in pixels.
const STEP: u32 = 32;
/// The smallest and the largest long side of a thumbnail drawn, in pixels.
const LEAST_SIDE: u32 = 64;
const MOST_SIDE: u32 = 1024;

/// A page's thumbnail: as large as fits in `BOX` with the page's shape; a page without a size
/// (none is 0, `Column::new`) as the box.
pub(crate) fn thumb_size([w, h]: [f32; 2]) -> [f32; 2] {
    if w <= 0.0 || h <= 0.0 {
        return BOX;
    }
    let scale = (BOX[0] / w).min(BOX[1] / h);
    // A page as thin as a line still has a thumbnail to see and click.
    [(w * scale).max(4.0), (h * scale).max(4.0)]
}

/// Where the thumbnails of a PDF's pages are in the strip.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Layout {
    /// The top of each page's row.
    pub(crate) tops: Vec<f32>,
    /// The size of each page's thumbnail.
    pub(crate) sizes: Vec<[f32; 2]>,
    /// The strip's whole height.
    pub(crate) total: f32,
}

impl Layout {
    /// For the pages of `sizes`, in PDF points (`Column::sizes`).
    pub(crate) fn new(sizes: &[[f32; 2]]) -> Self {
        let sizes: Vec<[f32; 2]> = sizes.iter().map(|s| thumb_size(*s)).collect();
        let mut tops = Vec::with_capacity(sizes.len());
        let mut y = 0.0;
        for s in &sizes {
            tops.push(y);
            y += row_height(*s);
        }
        Layout { tops, sizes, total: y }
    }

    pub(crate) fn pages(&self) -> usize {
        self.tops.len()
    }

    /// The top and the bottom of page `page`'s row.
    pub(crate) fn row(&self, page: usize) -> (f32, f32) {
        let top = self.tops[page];
        (top, top + row_height(self.sizes[page]))
    }

    /// The thumbnail of page `page` in a strip `width` wide: its left and top.
    pub(crate) fn thumb_at(&self, page: usize, width: f32) -> [f32; 2] {
        [(width - self.sizes[page][0]) / 2.0, self.tops[page] + ABOVE]
    }

    /// The rows a strip `height` high from `top` shows, all or in part: found by halves.
    pub(crate) fn visible(&self, top: f32, height: f32) -> Range<usize> {
        let first = self.tops.partition_point(|t| *t <= top).saturating_sub(1);
        let end = self.tops.partition_point(|t| *t < top + height);
        first.min(end)..end
    }

    /// The lowest the strip's top goes in a strip `height` high.
    pub(crate) fn max_top(&self, height: f32) -> f32 {
        (self.total - height).max(0.0)
    }

    /// Where the strip's top goes so that page `page`'s row is in sight in a strip `height` high
    /// from `top`: none when it is all there already; when it is there in part, the least move
    /// that shows it all; when it is out of sight, in the middle, with the pages around it.
    pub(crate) fn follow(&self, top: f32, height: f32, page: usize) -> Option<f32> {
        let last = self.pages().checked_sub(1)?;
        let (start, end) = self.row(page.min(last));
        let to = if start >= top && end <= top + height {
            return None;
        } else if end <= top || start >= top + height {
            (start + end - height) / 2.0
        } else if start < top {
            start
        } else {
            end - height
        };
        Some(to.clamp(0.0, self.max_top(height)))
    }
}

/// A row's height: the room above, the thumbnail, its number, the room under.
fn row_height(size: [f32; 2]) -> f32 {
    ABOVE + size[1] + NUMBER + BELOW
}

/// Where the strip is in a PDF: its top, and the page shown it last followed. The strip follows
/// the page shown only when that changes, so that the wheel scrolls the strip on its own between.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Place {
    pub(crate) top: f32,
    pub(crate) followed: Option<usize>,
}

impl Place {
    /// In a pass, page `shown` the page shown and the strip `height` high: the top the strip is
    /// brought to, when the page shown changed since the last pass and its row is not all in sight
    /// (also the first time, `followed` none).
    pub(crate) fn follow(&mut self, l: &Layout, height: f32, shown: usize) -> Option<f32> {
        if self.followed == Some(shown) {
            return None;
        }
        self.followed = Some(shown);
        let to = l.follow(self.top, height, shown)?;
        self.top = to;
        Some(to)
    }
}

/// The thumbnails to have drawn, the first first: those in sight, the page shown first among them,
/// then `AHEAD` after them and `AHEAD` before.
pub(crate) fn wanted(seen: Range<usize>, pages: usize, shown: usize) -> Vec<usize> {
    let mut out: Vec<usize> = seen.contains(&shown).then_some(shown).into_iter().collect();
    out.extend(seen.clone().filter(|p| *p != shown));
    out.extend((seen.end..pages).take(AHEAD));
    out.extend((0..seen.start).rev().take(AHEAD));
    out
}

/// The next thumbnail to ask the engine for, among `wanted`: the first never asked for.
pub(crate) fn next_ask(wanted: &[usize], asked: impl Fn(usize) -> bool) -> Option<usize> {
    wanted.iter().copied().find(|p| !asked(*p))
}

/// The thumbnails to let go, of `held` (page and bytes): never those `kept` (`wanted`); the
/// farthest from `middle` while all take more than `MEMORY`. Not for being far: back in sight
/// they are there at once.
pub(crate) fn to_drop(held: &[(usize, usize)], kept: &[usize], middle: usize) -> Vec<usize> {
    crate::pdf_column::farthest(held, kept, middle, MEMORY, usize::MAX)
}

/// The long side, in pixels, to draw a thumbnail `size` points large at on a screen of `ppp`
/// pixels per point: rounded up to `STEP`, from `LEAST_SIDE` to `MOST_SIDE`.
pub(crate) fn side(size: [f32; 2], ppp: f32) -> u32 {
    let px = (size[0].max(size[1]) * ppp).ceil().max(1.0) as u32;
    px.div_ceil(STEP).saturating_mul(STEP).clamp(LEAST_SIDE, MOST_SIDE)
}

#[cfg(test)]
mod tests {
    use super::*;

    const A4: [f32; 2] = [595.0, 842.0];
    const LANDSCAPE: [f32; 2] = [842.0, 595.0];

    fn rows(n: usize) -> Layout {
        Layout::new(&vec![A4; n])
    }

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.01
    }

    /// A thumbnail fits in the box with its page's shape; a page without a size, or one as thin as
    /// a line, still has one.
    #[test]
    fn the_size_of_a_thumbnail() {
        let [w, h] = thumb_size(A4);
        assert!(near(h, BOX[1]) && (w - 101.8).abs() < 0.1, "{w} {h}");
        let [w, h] = thumb_size(LANDSCAPE);
        assert!(near(w, BOX[0]) && (h - 79.1).abs() < 0.1, "{w} {h}");
        assert_eq!(thumb_size([0.0, 0.0]), BOX);
        assert_eq!(thumb_size([10_000.0, 1.0])[1], 4.0);
    }

    /// The rows one under the other, each as high as its thumbnail and its number, centred in the
    /// strip.
    #[test]
    fn where_the_thumbnails_are() {
        let l = Layout::new(&[A4, LANDSCAPE, A4]);
        let [a4, wide] = [A4, LANDSCAPE].map(|s| ABOVE + thumb_size(s)[1] + NUMBER + BELOW);
        assert!(near(l.tops[0], 0.0) && near(l.tops[1], a4) && near(l.tops[2], a4 + wide), "{:?}", l.tops);
        assert!(near(l.total, 2.0 * a4 + wide));
        assert!(near(l.row(1).0, a4) && near(l.row(1).1, a4 + wide));
        let [x, y] = l.thumb_at(1, WIDTH);
        assert!(near(x, (WIDTH - BOX[0]) / 2.0) && near(y, a4 + ABOVE), "{x} {y}");
        assert_eq!(Layout::new(&[]).total, 0.0);
    }

    /// The rows in sight, also in part.
    #[test]
    fn the_rows_in_sight() {
        let l = rows(100);
        let row = l.row(0).1;
        assert_eq!(l.visible(0.0, 500.0), 0..3);
        assert_eq!(l.visible(row, row), 1..2);
        assert_eq!(l.visible(row - 1.0, row), 0..2);
        assert_eq!(l.visible(l.max_top(500.0), 500.0), 97..100);
        assert_eq!(l.visible(l.total + 10.0, 500.0), 99..100);
        assert_eq!(Layout::new(&[]).visible(0.0, 500.0), 0..0);
    }

    /// The strip follows the page shown only when it changes: a row all in sight stays where it
    /// is; one in part is shown with the least move; one out of sight comes to the middle; the
    /// first and the last stop at the ends. Between two changes the wheel moves the strip freely.
    #[test]
    fn the_strip_follows_the_page_shown() {
        let l = rows(100);
        let row = l.row(0).1;
        let h = 3.5 * row;
        let mut p = Place::default();
        assert_eq!(p.follow(&l, h, 0), None, "the first page at the top already");
        assert_eq!(p.follow(&l, h, 2), None, "in sight");
        assert_eq!(p.follow(&l, h, 3), Some(4.0 * row - h), "in part under: the least move");
        assert_eq!(p.top, 4.0 * row - h);
        assert_eq!(p.follow(&l, h, 50), Some((101.0 * row - h) / 2.0), "out of sight: in the middle");
        // The wheel scrolled the strip; the same page shown does not bring it back.
        p.top = 0.0;
        assert_eq!(p.follow(&l, h, 50), None, "the wheel's place kept");
        assert_eq!(p.follow(&l, h, 99), Some(l.max_top(h)), "the last: the end of the strip");
        assert_eq!(p.follow(&l, h, 0), Some(0.0), "the first: the top");
        p.top = 10.0;
        p.followed = Some(9);
        assert_eq!(p.follow(&l, h, 0), Some(0.0), "in part above: its top");
        assert_eq!(l.follow(l.max_top(h), h, 1000), None, "past the last: the last, in sight");
        assert_eq!(Layout::new(&[]).follow(0.0, h, 0), None);
    }

    /// Those in sight first, the page shown first of them, then a few after and before; the next
    /// to ask is the first never asked.
    #[test]
    fn which_thumbnails_and_in_what_order() {
        assert_eq!(wanted(10..14, 100, 12), [12, 10, 11, 13, 14, 15, 16, 9, 8, 7]);
        assert_eq!(wanted(0..3, 4, 7), [0, 1, 2, 3]);
        assert_eq!(wanted(0..0, 0, 0), Vec::<usize>::new());
        let w = wanted(10..14, 100, 12);
        assert_eq!(next_ask(&w, |p| p == 12), Some(10));
        assert_eq!(next_ask(&w, |_| true), None);
    }

    /// Past the memory the farthest go, never those wanted; within it none, also far.
    #[test]
    fn the_memory_of_the_thumbnails() {
        let mb = 1 << 20;
        let held: Vec<(usize, usize)> = (0..30).map(|p| (p, mb)).collect();
        assert!(to_drop(&held, &[], 0).is_empty(), "30 MB within {} MB", MEMORY / mb);
        let held: Vec<(usize, usize)> = (0..40).map(|p| (p, 2 * mb)).collect();
        let gone = to_drop(&held, &[39, 38], 20);
        assert_eq!(gone.len(), 24, "80 MB down to 32: 24 of 2 MB");
        assert!(!gone.contains(&39) && !gone.contains(&38), "a thumbnail wanted let go: {gone:?}");
        assert!(gone.iter().all(|p| p.abs_diff(20) >= 7), "not the farthest: {gone:?}");
        let kept: usize = held.iter().filter(|(p, _)| !gone.contains(p)).map(|(_, b)| b).sum();
        assert!(kept <= MEMORY);
    }

    /// The pixels a thumbnail is drawn at: its points on the screen, in steps, within the limits.
    #[test]
    fn the_size_a_thumbnail_is_drawn_at() {
        assert_eq!(side(thumb_size(A4), 1.0), 160);
        assert_eq!(side(thumb_size(A4), 2.0), 288);
        assert_eq!(side([4.0, 4.0], 1.0), LEAST_SIDE);
        assert_eq!(side(BOX, 100.0), MOST_SIDE);
    }
}
