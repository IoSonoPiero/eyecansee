//! The pages of a PDF one under the other in the viewer (PDF35, #396; Piero's choices of 7/12),
//! without egui: where each page is at a zoom, the part of the column the window shows, the page
//! that has most of it, where Page Down, Home, the arrows, the wheel, dragging and the scroll bar
//! take the view, the zoom a PDF opens at and the zoom kept around the pointer, which pages to ask
//! the engine for and how large, and which to let go. Drawn by `pdf_column_view`.
//!
//! Sizes are in PDF points (1/72 inch) for the document and in screen points for the window. The
//! zoom counts the page's real size: 100% is a PDF point on 96/72 screen points, as browsers and
//! PDF readers count it (`REAL`).

use std::cell::RefCell;
use std::ops::Range;
use std::sync::Arc;

use crate::zoom::{self, Ask, Bounds};

/// Screen points per PDF point at 100%, the real size: a PDF point is 1/72 inch, a screen point
/// 1/96.
pub(crate) const REAL: f32 = 96.0 / 72.0;
/// The thin dark strip above the first page, between two pages and under the last, in screen
/// points whatever the zoom (choice 3).
pub(crate) const GAP: f32 = 6.0;
/// The scroll bars' width, at the right of the window (and at the bottom when the column is wider),
/// as a system's: the column is laid out beside the right one.
pub(crate) const BAR: f32 = 14.0;
/// Screen points one line of the mouse wheel scrolls, as egui counts a line (`viewer::notches`).
pub(crate) const LINE: f32 = 50.0;
/// The share of the window an arrow key scrolls (choice 7).
pub(crate) const ARROW: f32 = 0.1;
/// The largest zoom a PDF opens at, 400%: a page as small as a stamp does not fill the window.
const MOST_START: f32 = 4.0;
/// The smallest zoom, 10%, or the zoom a PDF opens at when smaller (a poster).
pub(crate) const LEAST: f32 = 0.1;
/// The long side of a page drawn for the viewer is a multiple of this, so that a zoom that
/// changes a little does not ask for the page again.
const STEP: u32 = 256;
/// The longest side the engine draws (`pdf_engine::MAX_SIDE`): past it a page grows as a picture.
pub(crate) const MOST: u32 = 8192;
/// Pages off the screen are drawn ahead at most this large: zoomed in, a page of 8192 pixels is
/// 190 MB.
const AHEAD_SIDE: u32 = crate::pdf::PAGE_SIDE;
/// The memory the drawn pages of a PDF may take; past it the pages farthest from the one shown go.
pub(crate) const MEMORY: usize = 512 << 20;
/// The longest side of a page in the column, in screen points (16/12 PNE): a file can say sizes
/// up to 3e38 points (a MediaBox written as a decimal number, which PDFium passes on). From
/// about 1.7e10 screen points the column's positions lost their precision (End showed a blank
/// column, Page Down went round; measured at 100% and 2000%); 2^27 leaves a margin for the
/// smallest zoom, where a page is ten times shorter. A larger page is drawn smaller, its shape
/// kept; its size in the status bar stays the file's.
const LONGEST: f64 = (1u64 << 27) as f64;
/// Pages farther than this from the one shown go even within `MEMORY`.
const FAR: usize = 8;
/// The memory the small copies of the pages drawn may take (`small_copy`), apart from `MEMORY`:
/// about 450 pages of A4 drawn at 100% on a screen of 1 pixel per point (320 × 226 pixels, 290 KB
/// each), 10 drawn at the largest (`SMALL_SIDE`, 1 MB each) still about 120.
pub(crate) const SMALL_MEMORY: usize = 128 << 20;
/// The longest side of a page's small copy, in pixels.
const SMALL_SIDE: usize = 512;
/// Millimetres in a PDF point (1/72 inch).
const MM: f32 = 25.4 / 72.0;
/// The shortest thumb of a scroll bar, in screen points: a PDF of 600 pages still has one to see
/// and grab (24 was hardly seen, Piero 7/12).
const THUMB: f32 = 48.0;
/// Screen points at the window's top and bottom where a result of Ctrl+F is not left
/// (`Move::Show`): the box of the search covers the top (two rows, `pdf_find_view::find_box`).
pub(crate) const SHOW_MARGIN: f32 = 88.0;

/// The pages of a PDF: their sizes in PDF points.
#[derive(Clone, Debug)]
pub(crate) struct Column {
    pub(crate) sizes: Vec<[f32; 2]>,
    /// Pages whose size the engine did not say (an engine before 1.1, `0 0`): as large as the first
    /// page until drawn (`drawn`).
    pub(crate) guessed: Vec<bool>,
    /// The size of page the zoom a PDF opens at fits to (`usual`), found once (PV.7, audit 8/12: sorting
    /// every page's width at each layout made a PDF of many pages slow).
    usual: [f32; 2],
    /// The last layout and its zoom: a pass of the viewer asks for it about ten times (PV.7).
    last: RefCell<Option<(f32, Arc<Layout>)>>,
}

impl PartialEq for Column {
    fn eq(&self, other: &Self) -> bool {
        (&self.sizes, &self.guessed) == (&other.sizes, &other.guessed)
    }
}

impl Column {
    /// At least one page (an engine says at least one): a US Letter one otherwise.
    pub(crate) fn new(mut sizes: Vec<[f32; 2]>, mut guessed: Vec<bool>) -> Self {
        if sizes.is_empty() {
            sizes.push([612.0, 792.0]);
        }
        guessed.resize(sizes.len(), false);
        let usual = [0, 1].map(|side| usual(&sizes, side));
        Column { sizes, guessed, usual, last: RefCell::new(None) }
    }

    pub(crate) fn pages(&self) -> usize {
        self.sizes.len()
    }

    /// The size of `page` in whole millimetres, for the status bar: as the engine said it, or as
    /// guessed with an engine before 1.1 and set right once the page is drawn (`drawn`).
    pub(crate) fn page_mm(&self, page: usize) -> Option<[u32; 2]> {
        self.sizes.get(page).map(|s| s.map(|pt| (pt * MM).round() as u32))
    }

    /// The zoom a PDF opens at in a window of `window` screen points (the column's part, without
    /// the scroll bar): a whole page in it, as a picture (Piero, 2/1: as wide as the window and at most at
    /// its real size, an A4 page on its side took less than half of a wide screen). At most `MOST_START`.
    pub(crate) fn start(&self, window: [f32; 2]) -> f32 {
        // Not over `usual * REAL`, infinite for a side near the largest number: a zoom of 0.
        let fit = |side: usize| (window[side] - 2.0 * GAP).max(1.0) / self.usual[side] / REAL;
        fit(0).min(fit(1)).min(MOST_START)
    }

    /// The zoom's limits, as zooms of the real size (1 = 100%): `fit` is the zoom a PDF opens at
    /// (0 goes back to it, − stops at it on the way down), the largest `max_zoom` percent of the
    /// Options.
    pub(crate) fn bounds(&self, window: [f32; 2], max_zoom: u32) -> Bounds {
        let fit = self.start(window);
        Bounds { fit, actual: 1.0, low: fit.min(LEAST), max: (max_zoom as f32 / 100.0).max(fit) }
    }

    /// Where the pages are at `zoom`: worked out once for a zoom, shared until the zoom or a
    /// page's size changes (PV.7).
    pub(crate) fn layout(&self, zoom: f32) -> Arc<Layout> {
        let mut last = self.last.borrow_mut();
        match &*last {
            Some((z, l)) if *z == zoom => l.clone(),
            _ => {
                let l = Arc::new(self.layout_at(zoom));
                *last = Some((zoom, l.clone()));
                l
            }
        }
    }

    fn layout_at(&self, zoom: f32) -> Layout {
        let scale = zoom * REAL;
        let sizes: Vec<[f32; 2]> = self.sizes.iter().map(|s| on_screen(*s, scale)).collect();
        let mut tops = Vec::with_capacity(sizes.len());
        let mut y = GAP;
        for s in &sizes {
            tops.push(y);
            y += s[1] + GAP;
        }
        let wide = sizes.iter().map(|s| s[0]).fold(0.0, f32::max) + 2.0 * GAP;
        Layout { scale, tops, sizes, total: y, wide }
    }

    /// Page `page` drawn `px` pixels wide and high: a size guessed takes the page's true shape, as
    /// wide as it was. True when it changed.
    pub(crate) fn drawn(&mut self, page: usize, px: [u32; 2]) -> bool {
        if !self.guessed.get(page).copied().unwrap_or(false) || px[0] == 0 {
            return false;
        }
        self.guessed[page] = false;
        self.last.take();
        let s = &mut self.sizes[page];
        let height = s[0] * px[1] as f32 / px[0] as f32;
        let changed = (height - s[1]).abs() > 0.5;
        s[1] = height;
        changed
    }
}

/// A page of `size` points at `scale`, in screen points: within `LONGEST`, its shape kept.
fn on_screen(size: [f32; 2], scale: f32) -> [f32; 2] {
    let longest = f64::from(size[0].max(size[1])) * f64::from(scale);
    if longest <= LONGEST {
        return size.map(|side| side * scale);
    }
    size.map(|side| (f64::from(side) * f64::from(scale) * (LONGEST / longest)) as f32)
}

/// The width (`side` 0) or the height (1) the zoom a PDF opens at fits to the window: the middle one of the
/// pages', so that one wide page (a fold-out) does not make all the others small.
fn usual(sizes: &[[f32; 2]], side: usize) -> f32 {
    let mut all: Vec<f32> = sizes.iter().map(|s| s[side]).filter(|v| *v > 0.0).collect();
    all.sort_by(f32::total_cmp);
    all.get(all.len() / 2).copied().unwrap_or(1.0)
}

/// The pages of a column at a zoom, in screen points from the top left of the column.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Layout {
    /// Screen points per PDF point.
    pub(crate) scale: f32,
    pub(crate) tops: Vec<f32>,
    pub(crate) sizes: Vec<[f32; 2]>,
    /// The column's height, the strips above and under included.
    pub(crate) total: f32,
    /// The widest page with its strips at the sides.
    pub(crate) wide: f32,
}

impl Layout {
    /// The page at `y` of the column and how far below its top (in the strip under it, past its
    /// height; above the first page, less than 0).
    fn at(&self, y: f32) -> (usize, f32) {
        let page = self.tops.partition_point(|t| *t <= y).saturating_sub(1);
        (page, y - self.tops[page])
    }

    /// Where the window starts to show page `page` (the strip above it in sight).
    pub(crate) fn start_of(&self, page: usize) -> f32 {
        self.tops[page] - GAP
    }

    /// The lowest the window's top goes in a window `height` high.
    pub(crate) fn max_top(&self, height: f32) -> f32 {
        (self.total - height).max(0.0)
    }

    /// The column's width in a window `width` wide: the window's, or the widest page's when wider.
    pub(crate) fn width(&self, width: f32) -> f32 {
        self.wide.max(width)
    }

    /// The column wider than a window `width` wide: the scroll bar at the bottom is shown.
    pub(crate) fn wide(&self, width: f32) -> bool {
        self.width(width) > width + 0.5
    }

    /// The left of page `page`, in the middle of a column in a window `width` wide.
    pub(crate) fn left_of(&self, page: usize, width: f32) -> f32 {
        (self.width(width) - self.sizes[page][0]) / 2.0
    }

    /// The pages a window `height` high from `top` shows: found by halves, the pages' bottoms going
    /// down the column as their tops (PV.7).
    pub(crate) fn visible(&self, top: f32, height: f32) -> Range<usize> {
        let after = self.tops.partition_point(|t| *t <= top);
        let first = match after.checked_sub(1) {
            Some(p) if self.tops[p] + self.sizes[p][1] > top => p,
            _ => after,
        };
        let end = self.tops.partition_point(|t| *t < top + height);
        first..end.max(first)
    }

    /// The page that takes most of a window `height` high from `top` (choice 4); the first of
    /// those that take as much.
    pub(crate) fn most_shown(&self, top: f32, height: f32) -> usize {
        let mut best = (0, -1.0);
        for page in self.visible(top, height) {
            let (t, h) = (self.tops[page], self.sizes[page][1]);
            let seen = (t + h).min(top + height) - t.max(top);
            if seen > best.1 + 0.5 {
                best = (page, seen);
            }
        }
        best.0
    }
}

/// The window of the pages in a viewer `size` big: the viewer less the scroll bar at the right, and
/// the one at the bottom when the pages are `wide`r than the window.
pub(crate) fn window([width, height]: [f32; 2], wide: bool) -> [f32; 2] {
    [width - BAR, height - if wide { BAR } else { 0.0 }]
}

/// The window, the zoom's largest of the Options and the PDF's pages: what the view is measured
/// against in a pass.
#[derive(Clone, Copy)]
pub(crate) struct Frame<'a> {
    pub(crate) column: &'a Column,
    /// The column's part of the viewer, in screen points: without the scroll bar.
    pub(crate) window: [f32; 2],
    pub(crate) max_zoom: u32,
}

impl Frame<'_> {
    pub(crate) fn bounds(&self) -> Bounds {
        self.column.bounds(self.window, self.max_zoom)
    }
}

/// Where the viewer is in a PDF, kept while EyeCanSee stays open (choice 11): the zoom and the
/// point of the column at the window's top, by page, so that it stays when the zoom or the window
/// change.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Place {
    /// The zoom (1 = the real size); none: the zoom a PDF opens at (`Column::start`), which
    /// follows the window.
    pub(crate) zoom: Option<f32>,
    pub(crate) page: usize,
    /// PDF points from the top of `page` to the window's top.
    pub(crate) into: f32,
    /// The page shown when the window was last drawn (`shown`).
    pub(crate) seen: usize,
    /// PDF points from the middle of the column to the window's middle.
    pub(crate) x: f32,
    /// The page Page Down, Page Up, Home, End, the status bar's arrows or its field went to: the
    /// page shown while it is on screen, also at the end of the column, where the window cannot
    /// bring it to the top.
    pub(crate) aim: Option<usize>,
}

/// What moves the view (`Place::go`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Move {
    /// Page Down (1) and Page Up (-1), and the status bar's arrows: the start of the page after or
    /// before the one shown (choices 4 and 5); past the last page the end of the column (choice 1).
    Page(i32),
    /// Home and End: the first page, the last (choice 6).
    First,
    Last,
    /// The page typed in the status bar (from 0; past the last, the last): its start.
    To(usize),
    /// Down (1) and Up (-1): a tenth of the window (choice 7).
    Arrow(i32),
    /// The wheel, two fingers on a touchpad, dragging: screen points, positive down and right.
    By([f32; 2]),
    /// A scroll bar dragged: the window's top, or its left, in the column.
    Top(f32),
    Left(f32),
    /// A result of Ctrl+F (#425): the box `rect` of page `page`, in points of the page, in sight;
    /// when it is not, in the middle of the window.
    Show { page: usize, rect: [f32; 4] },
}

/// What a pass asks of the zoom (`Place::zoom_by`), as `zoom::Input` for a picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Zooming {
    /// Notches of Ctrl and the wheel, up positive: ×1.3 each, around the pointer.
    pub(crate) wheel: f32,
    /// A touchpad's pinch, around the pointer: 1 without one.
    pub(crate) pinch: f32,
    /// + and −: ×1.5 around the window's middle.
    pub(crate) zoom_in: bool,
    pub(crate) zoom_out: bool,
    /// 0: the zoom a PDF opens at.
    pub(crate) start: bool,
    /// 1: 100%.
    pub(crate) actual: bool,
    /// The status bar's zoom.
    pub(crate) ask: Option<Ask>,
    /// The pointer over the window, from its top left.
    pub(crate) pointer: Option<[f32; 2]>,
}

impl Default for Zooming {
    fn default() -> Self {
        Zooming { wheel: 0.0, pinch: 1.0, zoom_in: false, zoom_out: false, start: false, actual: false, ask: None, pointer: None }
    }
}

/// A PDF opens at the start of its column: the strip above the first page in sight, as after Home.
impl Default for Place {
    fn default() -> Self {
        Place { zoom: None, page: 0, into: f32::MIN, seen: 0, x: 0.0, aim: None }
    }
}

impl Place {
    /// The page to go to when the one shown is no longer among the PDF's `pages`, taken out
    /// meanwhile: the last one now (Piero, 2/1).
    pub(crate) fn lost(&self, pages: usize) -> Option<Move> {
        (pages > 0 && self.seen >= pages).then(|| Move::To(pages - 1))
    }

    /// Back on a PDF that may have fewer pages now: within them.
    pub(crate) fn within(mut self, pages: usize) -> Self {
        if self.page >= pages {
            self = Place { zoom: self.zoom, ..Place::default() };
        }
        self.aim = self.aim.filter(|a| *a < pages);
        self
    }

    /// The zoom now, within the limits of `f`.
    pub(crate) fn zoom(&self, f: &Frame) -> f32 {
        let b = f.bounds();
        self.zoom.map_or(b.fit, |z| z.clamp(b.low, b.max))
    }

    pub(crate) fn layout(&self, f: &Frame) -> Arc<Layout> {
        f.column.layout(self.zoom(f))
    }

    /// The window's top in the column of `l`.
    pub(crate) fn top(&self, l: &Layout) -> f32 {
        let page = self.page.min(l.tops.len().saturating_sub(1));
        l.tops.get(page).map_or(0.0, |t| (t + self.into * l.scale).max(0.0))
    }

    /// The window's left in the column of `l`, in a window `width` wide.
    pub(crate) fn left(&self, l: &Layout, width: f32) -> f32 {
        let room = l.width(width) - width;
        (room / 2.0 + self.x * l.scale).clamp(0.0, room)
    }

    fn set_top(&mut self, l: &Layout, y: f32, height: f32) {
        let (page, into) = l.at(y.clamp(0.0, l.max_top(height)));
        (self.page, self.into) = (page, into / l.scale);
    }

    fn set_left(&mut self, l: &Layout, left: f32, width: f32) {
        let room = l.width(width) - width;
        self.x = (left.clamp(0.0, room) - room / 2.0) / l.scale;
    }

    /// The page shown, for the number and for Page Down (choice 4): the one gone to while it is on
    /// screen, otherwise the one that takes most of the window.
    pub(crate) fn shown(&self, l: &Layout, height: f32) -> usize {
        let top = self.top(l);
        match self.aim {
            Some(a) if l.visible(top, height).contains(&a) => a,
            _ => l.most_shown(top, height),
        }
    }

    /// The view after `mv`.
    pub(crate) fn go(&mut self, f: &Frame, mv: Move) {
        let l = self.layout(f);
        let [width, height] = f.window;
        let last = l.tops.len().saturating_sub(1) as i64;
        let page = |to: i64| to.clamp(0, last) as usize;
        match mv {
            Move::Page(by) => {
                let at = self.shown(&l, height) as i64;
                let to = page(at + i64::from(by));
                // No page to go to: the end of the column, or its start.
                let y = match () {
                    _ if to as i64 == at && by > 0 => l.max_top(height),
                    _ => l.start_of(to),
                };
                self.set_top(&l, y, height);
                self.aim = Some(to);
            }
            Move::First | Move::Last | Move::To(_) => {
                let to = match mv {
                    Move::First => 0,
                    Move::To(to) => page(to as i64),
                    _ => page(last),
                };
                self.set_top(&l, l.start_of(to), height);
                self.aim = Some(to);
            }
            Move::Arrow(by) => self.scroll(&l, [0.0, by as f32 * ARROW * height], f.window),
            Move::By(by) => self.scroll(&l, by, f.window),
            Move::Top(y) => {
                self.set_top(&l, y, height);
                self.aim = None;
            }
            Move::Left(x) => self.set_left(&l, x, width),
            Move::Show { page, rect } => self.show(&l, page, rect, f.window),
        }
    }

    /// `Move::Show`: the box in sight, clear of the box of Ctrl+F at the window's top
    /// (`SHOW_MARGIN`, as far from the bottom too); otherwise brought to the middle.
    fn show(&mut self, l: &Layout, page: usize, rect: [f32; 4], [width, height]: [f32; 2]) {
        let Some(&page_top) = l.tops.get(page) else { return };
        let (y0, y1) = (page_top + rect[1] * l.scale, page_top + rect[3] * l.scale);
        let top = self.top(l);
        let margin = SHOW_MARGIN.min(height / 4.0);
        if y0 < top + margin || y1 > top + height - margin {
            self.set_top(l, (y0 + y1 - height) / 2.0, height);
            self.aim = None;
        }
        let page_left = l.left_of(page, width);
        let (x0, x1) = (page_left + rect[0] * l.scale, page_left + rect[2] * l.scale);
        let left = self.left(l, width);
        if x0 < left || x1 > left + width {
            self.set_left(l, (x0 + x1 - width) / 2.0, width);
        }
    }

    fn scroll(&mut self, l: &Layout, [dx, dy]: [f32; 2], [width, height]: [f32; 2]) {
        if dy != 0.0 {
            self.set_top(l, self.top(l) + dy, height);
            self.aim = None;
        }
        if dx != 0.0 {
            self.set_left(l, self.left(l, width) + dx, width);
        }
    }

    /// The zoom after `z` (Ctrl + the wheel and the pinch around the pointer, the keys and the
    /// status bar around the window's middle, as for a picture, `zoom::step`): the point of the
    /// PDF there stays there. True when the zoom changed.
    pub(crate) fn zoom_by(&mut self, f: &Frame, z: Zooming) -> bool {
        let b = f.bounds();
        let scale = self.zoom(f);
        let middle = f.window.map(|side| side / 2.0);
        let (zoom_in, zoom_out) = (z.zoom_in || z.ask == Some(Ask::In), z.zoom_out || z.ask == Some(Ask::Out));
        let mut target = scale * 1.3f32.powf(z.wheel) * z.pinch;
        let mut anchor = z.pointer.filter(|_| z.wheel != 0.0 || z.pinch != 1.0).unwrap_or(middle);
        if zoom_in || zoom_out {
            target = scale * if zoom_in { 1.5 } else { 1.0 / 1.5 };
            anchor = middle;
        }
        if z.actual {
            (target, anchor) = (b.actual, middle);
        }
        let target = match z.ask {
            Some(Ask::To(asked)) => {
                anchor = middle;
                zoom::reach(asked, b)
            }
            // Straight there: 100% may be under the zoom it opens at, where `settle` stops.
            None if z.actual => b.actual,
            _ => zoom::settle(scale, target, b),
        };
        let start = z.start || target == b.fit;
        let zoom = if start { None } else { Some(target) };
        if zoom == self.zoom {
            return false;
        }
        if z.start {
            anchor = middle;
        }
        let before = self.layout(f);
        let [ax, ay] = anchor;
        let (page, into) = before.at(self.top(&before) + ay);
        let across = (self.left(&before, f.window[0]) + ax - before.width(f.window[0]) / 2.0) / before.scale;
        let into = into / before.scale;
        self.zoom = zoom;
        let after = self.layout(f);
        self.set_top(&after, after.tops[page] + into * after.scale - ay, f.window[1]);
        self.set_left(&after, after.width(f.window[0]) / 2.0 + across * after.scale - ax, f.window[0]);
        true
    }
}

/// The long side in pixels a page of `size` PDF points is drawn at for `scale` screen points per
/// PDF point on a screen of `ppp` pixels per point: rounded up to `STEP`, at most `MOST`.
pub(crate) fn side(size: [f32; 2], scale: f32, ppp: f32) -> u32 {
    let px = size[0].max(size[1]) * scale * ppp;
    let steps = (px / STEP as f32).ceil().clamp(1.0, (MOST / STEP) as f32) as u32;
    steps * STEP
}

/// The pages to have drawn, the first first: those on screen, the one shown first, then one before
/// and two after; with whether each is on screen.
pub(crate) fn wanted(l: &Layout, top: f32, height: f32, shown: usize) -> Vec<(usize, bool)> {
    let seen = l.visible(top, height);
    let mut out = vec![(shown, true)];
    out.extend(seen.clone().filter(|p| *p != shown).map(|p| (p, true)));
    let pages = l.tops.len();
    let ahead = [seen.start.checked_sub(1), Some(seen.end), Some(seen.end + 1)];
    out.extend(ahead.into_iter().flatten().filter(|p| *p < pages && !seen.contains(p)).map(|p| (p, false)));
    out
}

/// The side to draw a page at: `side` on screen, at most `AHEAD_SIDE` ahead of it.
pub(crate) fn need(side: u32, on_screen: bool) -> u32 {
    if on_screen { side } else { side.min(AHEAD_SIDE) }
}

/// The next page to ask the engine for, and its side, among `wanted` (`wanted`): one never asked
/// for, then, when the zoom has stopped (`sharpen`), one on screen asked smaller than it is now
/// (`need`). `asked` is the side asked for each page, not the one that came: the engine draws
/// no larger than `MOST`, the stand-in of the tests 80 pixels.
pub(crate) fn next_ask(wanted: &[(usize, bool)], need: impl Fn(usize, bool) -> u32, asked: impl Fn(usize) -> Option<u32>, sharpen: bool) -> Option<(usize, u32)> {
    if let Some(&(page, on)) = wanted.iter().find(|(p, _)| asked(*p).is_none()) {
        return Some((page, need(page, on)));
    }
    if !sharpen {
        return None;
    }
    wanted.iter().filter(|(_, on)| *on).find_map(|&(page, on)| {
        let side = need(page, on);
        asked(page).is_some_and(|a| a < side).then_some((page, side))
    })
}

/// The drawn pages to let go, of `held` (page and bytes): never those `kept` (`wanted`); the
/// others farther than `FAR` from `shown`, and the farthest while all take more than `budget`.
pub(crate) fn to_drop(held: &[(usize, usize)], kept: &[usize], shown: usize, budget: usize) -> Vec<usize> {
    farthest(held, kept, shown, budget, FAR)
}

/// The small copies to let go, of `held` (page and bytes): never those `kept`, the farthest from
/// `shown` while all take more than `SMALL_MEMORY`; not for being far, as the drawn pages.
pub(crate) fn small_to_drop(held: &[(usize, usize)], kept: &[usize], shown: usize) -> Vec<usize> {
    farthest(held, kept, shown, SMALL_MEMORY, usize::MAX)
}

/// Of `held` (page and bytes), all but those `kept`: those farther than `far` from `shown`, and the
/// farthest while all take more than `budget`.
pub(crate) fn farthest(held: &[(usize, usize)], kept: &[usize], shown: usize, budget: usize, far: usize) -> Vec<usize> {
    let mut total: usize = held.iter().map(|(_, b)| b).sum();
    let mut others: Vec<(usize, usize)> = held.iter().copied().filter(|(p, _)| !kept.contains(p)).collect();
    others.sort_by_key(|(p, _)| std::cmp::Reverse(p.abs_diff(shown)));
    let mut out = Vec::new();
    for (page, bytes) in others {
        if total > budget || page.abs_diff(shown) > far {
            out.push(page);
            total -= bytes;
        }
    }
    out
}

/// Which copy of a page just drawn to keep as its small copy (Piero, 7/12): of `sizes`, the page's
/// and those of its halved copies (`mipmap::halves`, made anyway: nothing is drawn again), the
/// first about a quarter of the page on each side or smaller, and not longer than `SMALL_SIDE`; the
/// smallest when none is. While the page is there it takes no memory of its own.
pub(crate) fn small_copy(sizes: &[[usize; 2]]) -> usize {
    let long = |s: &[usize; 2]| s[0].max(s[1]);
    let most = sizes.first().map_or(0, |s| (long(s) / 4).min(SMALL_SIDE));
    sizes.iter().position(|s| long(s) <= most).unwrap_or(sizes.len().saturating_sub(1))
}

/// What a page of the column shows (Piero, 7/12): drawn; its small copy stretched to the page,
/// blurred, until it is drawn again, as when coming back to a page let go; a grey sheet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Look {
    Sharp,
    Small,
    Grey,
}

impl Look {
    pub(crate) fn of(sharp: bool, small: bool) -> Self {
        match (sharp, small) {
            (true, _) => Look::Sharp,
            (false, true) => Look::Small,
            (false, false) => Look::Grey,
        }
    }
}

/// The thumb of a scroll bar `track` long, for a window `view` long over a column `content`
/// long, the window at `offset`: its start on the track and its length; none when the column fits.
pub(crate) fn thumb(track: f32, view: f32, content: f32, offset: f32) -> Option<(f32, f32)> {
    if content <= view + 0.5 || track <= 0.0 {
        return None;
    }
    let len = (track * view / content).clamp(THUMB.min(track), track);
    let at = (track - len) * (offset / (content - view)).clamp(0.0, 1.0);
    Some((at, len))
}

/// The window's offset when the thumb (`thumb`), `len` long, starts at `thumb_at` on the track:
/// dragged there, or brought by a click on the track.
pub(crate) fn thumb_to(track: f32, view: f32, content: f32, thumb_at: f32, len: f32) -> f32 {
    let room = (track - len).max(1.0);
    (thumb_at.clamp(0.0, room) / room) * (content - view).max(0.0)
}

#[cfg(test)]
mod tests;
