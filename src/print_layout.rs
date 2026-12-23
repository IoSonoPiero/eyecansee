//! Printing (#385, feature `print`) and saving as PDF (#22, `encode::pdf`): where an image goes on a sheet of paper, without the
//! interface and without the system's print calls, which come with the print windows of Linux
//! (the print portal) and of Windows. The "simple print": one image a sheet, the sheet turned like
//! the image, the whole image inside the area the printer can print on, never cut and never
//! enlarged past its natural size, centred. A PDF's pages are scaled as Options > PDF says
//! (`place_scaled`): at their true size at first, on the paper rather than in that area. The print
//! window (PS4) chooses more for both (`Layout`, `place_at`): the scaling, one of nine positions, a
//! margin beyond the printer's.
//!
//! Lengths in points, 1/72 of an inch, the unit of PDF; the origin is the top left corner of the
//! sheet, y downwards. On Windows a printer draws from the corner of its printable area instead:
//! `print_win_page::target` takes the rectangle there, on the sheet the printer gives after the
//! turn (`print_win_page::sheet`), never on one turned by `Sheet::turned`, whose margins are only
//! an estimate.
//!
//! The image's size is the one shown, after the rotation from its EXIF.

// The paper in millimetres and the sheet turned by estimate (`Sheet::turned`, `pages`) are the
// print portal's, on Linux; Windows reads the sheet from the printer after turning it (print_win).
// Without `print` only what a saved PDF needs is used.
#![cfg_attr(any(windows, not(feature = "print")), allow(dead_code))]

use serde::{Deserialize, Serialize};

use crate::encode::density::{Density, Unit};
use crate::settings::PrintScaling;

pub const POINTS_PER_INCH: f64 = 72.0;
const MM_PER_INCH: f64 = 25.4;
const CM_PER_INCH: f64 = 2.54;

/// The natural size of an image is its pixels at its density, kept between these two: under
/// 96 dpi (a common screen's) the pixels show on paper, and 72 dpi is what cameras and phones
/// write without meaning it; over 300 dpi (a photo print's) the eye sees no more detail and the
/// image only gets smaller, down to the size of the film for a film scan at 4000 dpi. A file
/// without a density prints at 96 dpi, as big as on such a screen at 100 %.
pub const MIN_DPI: f64 = 96.0;
pub const MAX_DPI: f64 = 300.0;

/// Points from millimetres (the print portal gives the paper and its margins in millimetres).
pub fn mm(v: f64) -> f64 {
    v / MM_PER_INCH * POINTS_PER_INCH
}

/// Millimetres from points, to a hundredth: what the system gives in points or in a printer's
/// pixels comes back as the paper's own numbers.
fn in_mm(points: f64) -> f64 {
    (points / POINTS_PER_INCH * MM_PER_INCH * 100.0).round() / 100.0
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Orientation {
    Portrait,
    Landscape,
}

/// The way the sheet should be turned for an image of `width` × `height` pixels (as shown);
/// `None` for a square one, which takes the sheet as it is.
pub fn orientation(width: u32, height: u32) -> Option<Orientation> {
    match width.cmp(&height) {
        std::cmp::Ordering::Greater => Some(Orientation::Landscape),
        std::cmp::Ordering::Less => Some(Orientation::Portrait),
        std::cmp::Ordering::Equal => None,
    }
}

/// The dots per inch an image prints at in its natural size: its density, between `MIN_DPI`
/// and `MAX_DPI`. Square pixels as on screen: with two densities the higher one, so that
/// neither side is enlarged. A density with no unit, or none, gives `MIN_DPI`.
pub fn natural_dpi(density: Option<&Density>) -> f64 {
    let per_inch = |(n, d): (u32, u32)| n as f64 / d as f64;
    let dpi = density.and_then(|d| {
        let k = match d.unit {
            Unit::Inch => 1.0,
            Unit::Cm => CM_PER_INCH,
            Unit::Aspect => return None,
        };
        Some(per_inch(d.x).max(per_inch(d.y)) * k)
    });
    match dpi {
        Some(v) if v.is_finite() => v.clamp(MIN_DPI, MAX_DPI),
        _ => MIN_DPI,
    }
}

/// A rectangle in points.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Rect {
    fn right(&self) -> f64 {
        self.x + self.width
    }

    fn bottom(&self) -> f64 {
        self.y + self.height
    }

    fn is_finite(&self) -> bool {
        [self.x, self.y, self.width, self.height].iter().all(|v| v.is_finite())
    }
}

/// A sheet of paper as the system gives it, already turned: its size and the area the printer
/// can print on.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Sheet {
    pub width: f64,
    pub height: f64,
    pub printable: Rect,
}

impl Sheet {
    /// From the paper's size and the margins the printer needs, as the print portal gives them.
    pub fn with_margins(width: f64, height: f64, top: f64, right: f64, bottom: f64, left: f64) -> Sheet {
        let printable = Rect { x: left, y: top, width: width - left - right, height: height - top - bottom };
        Sheet { width, height, printable }
    }

    /// `None` for a square sheet.
    pub fn orientation(&self) -> Option<Orientation> {
        if self.width > self.height {
            Some(Orientation::Landscape)
        } else if self.width < self.height {
            Some(Orientation::Portrait)
        } else {
            None
        }
    }

    /// The same paper a quarter turn round. Which way the printer turns it is not known here, so
    /// each margin of the turned sheet is the larger of the two it can come from: top and bottom
    /// go to the sides and the sides to top and bottom, both ways round.
    pub fn turned(&self) -> Sheet {
        let p = &self.printable;
        let (top, bottom) = (p.y, self.height - p.bottom());
        let (left, right) = (p.x, self.width - p.right());
        let side = top.max(bottom);
        let end = left.max(right);
        Sheet::with_margins(self.height, self.width, end, side, end, side)
    }

    /// The printable area cut to the paper; `None` if nothing of it is left, or for numbers that
    /// are not numbers.
    fn area(&self) -> Option<Rect> {
        let p = &self.printable;
        if !p.is_finite() || !self.width.is_finite() || !self.height.is_finite() {
            return None;
        }
        let (x, y) = (p.x.max(0.0), p.y.max(0.0));
        let (right, bottom) = (p.right().min(self.width), p.bottom().min(self.height));
        (right > x && bottom > y).then_some(Rect { x, y, width: right - x, height: bottom - y })
    }
}

/// A paper upright, in millimetres, with the margins its printer cannot print on (top, right,
/// bottom, left): the one of the last print, which the print window's preview shows (PS4). A4 with
/// margins as wide as most printers need until something was printed. Here, not with the print
/// window's choices (`print::options`): the settings keep it also without the feature `print`.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
pub struct Paper {
    pub width: f64,
    pub height: f64,
    pub margins: [f64; 4],
}

impl Default for Paper {
    fn default() -> Paper {
        Paper { width: 210.0, height: 297.0, margins: [5.0; 4] }
    }
}

impl Paper {
    /// The paper of `sheet`, as the system gave it; turned upright by `Sheet::turned`, so with
    /// margins that can be wider than the printer's own.
    pub fn of(sheet: &Sheet) -> Paper {
        let s = if sheet.orientation() == Some(Orientation::Landscape) { sheet.turned() } else { *sheet };
        let p = &s.printable;
        let margins = [p.y, s.width - p.right(), s.height - p.bottom(), p.x].map(|m| in_mm(m).max(0.0));
        Paper { width: in_mm(s.width), height: in_mm(s.height), margins }
    }

    /// The sheet to lay a preview out on. Numbers that make no paper (a settings.json changed by
    /// hand): the paper of the first time.
    #[allow(dead_code)] // The preview (PS4, parts A and B).
    pub fn sheet(&self) -> Sheet {
        let made = |p: &Paper| {
            let [top, right, bottom, left] = p.margins.map(mm);
            Sheet::with_margins(mm(p.width), mm(p.height), top, right, bottom, left)
        };
        let sheet = made(self);
        let fine = self.width > 0.0 && self.height > 0.0 && self.margins.iter().all(|m| *m >= 0.0) && sheet.area().is_some();
        if fine { sheet } else { made(&Paper::default()) }
    }
}

/// Where a picture goes on the sheet (PS4): in the middle at first.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "snake_case")]
pub enum Position {
    TopLeft,
    Top,
    TopRight,
    Left,
    #[default]
    Centre,
    Right,
    BottomLeft,
    Bottom,
    BottomRight,
}

/// One of the three places along a side of the sheet.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Place {
    Start,
    Middle,
    End,
}

impl Position {
    /// The nine, row by row from the top left corner.
    #[allow(dead_code)] // The print window (PS4, part B).
    pub const ALL: [Position; 9] = {
        use Position::*;
        [TopLeft, Top, TopRight, Left, Centre, Right, BottomLeft, Bottom, BottomRight]
    };

    /// Across and down the sheet.
    fn places(self) -> (Place, Place) {
        use Place::*;
        match self {
            Position::TopLeft => (Start, Start),
            Position::Top => (Middle, Start),
            Position::TopRight => (End, Start),
            Position::Left => (Start, Middle),
            Position::Centre => (Middle, Middle),
            Position::Right => (End, Middle),
            Position::BottomLeft => (Start, End),
            Position::Bottom => (Middle, End),
            Position::BottomRight => (End, End),
        }
    }
}

/// How a picture is laid on its sheet, as the print window chooses it (PS4).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Layout {
    pub scaling: PrintScaling,
    pub position: Position,
    /// Points left free on each side, more than the printer's own margins.
    pub margin: f64,
}

impl Layout {
    /// `scaling` alone: in the centre, without a margin.
    pub fn plain(scaling: PrintScaling) -> Layout {
        Layout { scaling, position: Position::Centre, margin: 0.0 }
    }
}

/// A picture on its sheet.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Placed {
    /// Where what is printed of it goes, in points.
    pub image: Rect,
    /// The part of the picture that is printed, from 0 to 1 across and down: all of it (`WHOLE`),
    /// but for `Fill`.
    pub keep: Rect,
}

/// All of a picture (`Placed::keep`).
pub const WHOLE: Rect = Rect { x: 0.0, y: 0.0, width: 1.0, height: 1.0 };

/// The most a margin (`Layout::margin`) takes on each side, of the shorter side of the printable
/// area: a paper smaller than the one of the preview, chosen afterwards, still prints something.
const MOST_MARGIN: f64 = 0.45;

/// Where an image of `width` × `height` pixels goes on `sheet`, printed at `dpi` (see
/// `natural_dpi`): at its natural size, or smaller to fit the printable area whole; centred on
/// the sheet, then moved just as far as it takes to be inside the printable area, so that with
/// a wider margin on one side a small image still sits in the middle of the paper. `None` for an
/// image with no pixels, a density that is not a number above zero or a sheet with no printable
/// area. The program calls `place_at`, or `page` for a saved PDF; this one, and `pages`, keep the
/// tests of the images' place as they were.
#[cfg(test)]
pub fn place(width: u32, height: u32, dpi: f64, sheet: &Sheet) -> Option<Rect> {
    place_scaled(width, height, dpi, sheet, PrintScaling::Shrink)
}

/// As `place`, with `scaling` (Options > PDF, Print scaling, as Papers; Piero, 11/12): `Shrink`
/// is `place`; `Fit` makes it larger too, to the printable area; `None` keeps its natural size,
/// measured against the paper rather than the printable area (only one larger than the paper is
/// made smaller, to the paper), centred on the paper even where that crosses the printer's
/// margins: what falls on them may not come out.
pub fn place_scaled(width: u32, height: u32, dpi: f64, sheet: &Sheet, scaling: PrintScaling) -> Option<Rect> {
    place_at(width, height, dpi, sheet, &Layout::plain(scaling)).map(|p| p.image)
}

/// As `place_scaled`, with the position and the margin too (PS4); in the `Centre` and without a
/// margin it is `place_scaled`. The margin makes the printable area smaller, all round. A position
/// on a side puts the image against that edge of the area.
///
/// `None` keeps the true size whatever the margin, which then only moves the image; one that does
/// not fit in the area goes past it by as little as it can, never past the paper. `Fill` covers the
/// area whole, larger or smaller, and leaves out of the image what goes past it: the position says
/// which part stays.
pub fn place_at(width: u32, height: u32, dpi: f64, sheet: &Sheet, layout: &Layout) -> Option<Placed> {
    let area = inset(sheet.area()?, layout.margin);
    if width == 0 || height == 0 || !dpi.is_finite() || dpi <= 0.0 {
        return None;
    }
    let natural = |px: u32| px as f64 / dpi * POINTS_PER_INCH;
    let (w, h) = (natural(width), natural(height));
    let (across, down) = layout.position.places();
    let fit = |across: f64, down: f64| (across / w).min(down / h);
    let scale = match layout.scaling {
        PrintScaling::None => fit(sheet.width, sheet.height).min(1.0),
        PrintScaling::Shrink => fit(area.width, area.height).min(1.0),
        PrintScaling::Fit => fit(area.width, area.height),
        PrintScaling::Fill => {
            let scale = (area.width / w).max(area.height / h);
            let (x, width) = kept(across, area.width / (w * scale));
            let (y, height) = kept(down, area.height / (h * scale));
            return Some(Placed { image: area, keep: Rect { x, y, width, height } });
        }
    };
    let (w, h) = (w * scale, h * scale);
    let (x, y) = if layout.scaling == PrintScaling::None {
        (true_size(across, w, sheet.width, area.x, area.right()), true_size(down, h, sheet.height, area.y, area.bottom()))
    } else {
        (inside(across, w, sheet.width, area.x, area.right()), inside(down, h, sheet.height, area.y, area.bottom()))
    };
    Some(Placed { image: Rect { x, y, width: w, height: h }, keep: WHOLE })
}

/// `area` smaller by `margin` on each side, at most `MOST_MARGIN` of its shorter side.
fn inset(area: Rect, margin: f64) -> Rect {
    let most = area.width.min(area.height) * MOST_MARGIN;
    let m = if margin.is_finite() { margin.clamp(0.0, most) } else { 0.0 };
    Rect { x: area.x + m, y: area.y + m, width: area.width - 2.0 * m, height: area.height - 2.0 * m }
}

/// The start and the length of the part that stays of a side, `part` of it (from 0 to 1).
fn kept(place: Place, part: f64) -> (f64, f64) {
    let part = part.min(1.0);
    let start = match place {
        Place::Start => 0.0,
        Place::Middle => (1.0 - part) / 2.0,
        Place::End => 1.0 - part,
    };
    (start, part)
}

/// Where a side `len` long starts on a sheet `paper` long, inside the area from `start` to `end`:
/// the middle is the paper's.
fn inside(place: Place, len: f64, paper: f64, start: f64, end: f64) -> f64 {
    let at = match place {
        Place::Start => start,
        Place::Middle => (paper - len) / 2.0,
        Place::End => end - len,
    };
    // The rounding of the scale can leave the image a hair larger than the area: the clamp
    // takes the area's edge first.
    at.min(end - len).max(start)
}

/// As `inside`, of an image at its true size, which can be longer than the area: against the edge
/// asked for as long as the paper has room for it.
fn true_size(place: Place, len: f64, paper: f64, start: f64, end: f64) -> f64 {
    match place {
        Place::Start => start.min(paper - len).max(0.0),
        Place::Middle => (paper - len) / 2.0,
        Place::End => (end - len).max(0.0),
    }
}

/// An image to print: its size in pixels as shown and its density, if the file has one.
#[derive(Clone, Copy, Debug)]
pub struct Item {
    pub width: u32,
    pub height: u32,
    pub density: Option<Density>,
}

/// One sheet of the print.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Page {
    /// Which of the images, in the order given.
    pub item: usize,
    /// The sheet, turned like the image.
    pub sheet: Sheet,
    pub image: Rect,
}

/// The sheets for `items`, one an image, in their order: each sheet turned like its image (a
/// square image takes `sheet` as it is). `None` if one of them cannot be placed (see `place`).
#[cfg(test)]
pub fn pages(items: &[Item], sheet: &Sheet) -> Option<Vec<Page>> {
    items.iter().enumerate().map(|(i, it)| page(i, it, sheet, PrintScaling::Shrink)).collect()
}

/// The sheet of `it`, the `item`-th, turned like it, and its place there with `scaling` (see
/// `place_scaled`), as a saved PDF has it.
pub fn page(item: usize, it: &Item, sheet: &Sheet, scaling: PrintScaling) -> Option<Page> {
    let sheet = turned_like(it, sheet);
    let image = place_scaled(it.width, it.height, natural_dpi(it.density.as_ref()), &sheet, scaling)?;
    Some(Page { item, sheet, image })
}

/// As `page`, laid out as the print window says (PS4, `place_at`).
pub fn page_at(item: &Item, sheet: &Sheet, layout: &Layout) -> Option<(Sheet, Placed)> {
    let sheet = turned_like(item, sheet);
    Some((sheet, place_at(item.width, item.height, natural_dpi(item.density.as_ref()), &sheet, layout)?))
}

/// `sheet` turned like `it`; as it is for a square image.
fn turned_like(it: &Item, sheet: &Sheet) -> Sheet {
    let want = orientation(it.width, it.height);
    let turn = want.is_some() && sheet.orientation().is_some() && want != sheet.orientation();
    if turn { sheet.turned() } else { *sheet }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A4 portrait with 5 mm margins all round, as many printers have.
    fn a4() -> Sheet {
        Sheet::with_margins(mm(210.0), mm(297.0), mm(5.0), mm(5.0), mm(5.0), mm(5.0))
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }

    fn inside(r: &Rect, s: &Sheet) -> bool {
        let p = &s.printable;
        r.x >= p.x - 1e-9 && r.y >= p.y - 1e-9 && r.right() <= p.right() + 1e-9 && r.bottom() <= p.bottom() + 1e-9
    }

    fn inch(dpi: u32) -> Density {
        Density { unit: Unit::Inch, x: (dpi, 1), y: (dpi, 1) }
    }

    #[test]
    fn points_from_millimetres() {
        assert!(close(mm(25.4), 72.0));
        assert!(close(mm(210.0), 595.275_590_551));
    }

    #[test]
    fn orientation_follows_the_image() {
        assert_eq!(orientation(3000, 4000), Some(Orientation::Portrait));
        assert_eq!(orientation(4000, 3000), Some(Orientation::Landscape));
        assert_eq!(orientation(500, 500), None);
        assert_eq!(a4().orientation(), Some(Orientation::Portrait));
        assert_eq!(a4().turned().orientation(), Some(Orientation::Landscape));
    }

    /// A phone photo, portrait, far bigger than the sheet: as wide as the printable area, in the
    /// middle of the sheet.
    #[test]
    fn a_big_portrait_image_fills_the_width_and_is_centred() {
        let s = a4();
        let r = place(3000, 4000, MIN_DPI, &s).unwrap();
        assert!(close(r.width, s.printable.width));
        assert!(close(r.height, r.width * 4.0 / 3.0));
        assert!(close(r.x + r.width / 2.0, s.width / 2.0));
        assert!(close(r.y + r.height / 2.0, s.height / 2.0));
        assert!(inside(&r, &s));
    }

    /// A landscape photo turns the sheet; 4:3 is taller than the printable area of a landscape A4,
    /// so it fills its height.
    #[test]
    fn a_landscape_image_turns_the_sheet() {
        let p = pages(&[Item { width: 4000, height: 3000, density: None }], &a4()).unwrap();
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].sheet.orientation(), Some(Orientation::Landscape));
        assert!(close(p[0].sheet.width, mm(297.0)));
        assert!(close(p[0].image.height, p[0].sheet.printable.height));
        assert!(close(p[0].image.x + p[0].image.width / 2.0, p[0].sheet.width / 2.0));
        assert!(inside(&p[0].image, &p[0].sheet));
    }

    /// 640 × 480 at 96 dpi is 480 × 360 points: smaller than the sheet, so not enlarged.
    #[test]
    fn a_small_image_is_not_enlarged() {
        let s = a4();
        let r = place(640, 480, MIN_DPI, &s).unwrap();
        assert!(close(r.width, 480.0) && close(r.height, 360.0));
        assert!(close(r.x, (s.width - 480.0) / 2.0));
        assert!(close(r.y, (s.height - 360.0) / 2.0));
        let icon = place(16, 16, MIN_DPI, &s).unwrap();
        assert!(close(icon.width, 12.0));
    }

    /// An enormous panorama: as wide as the printable area, the height follows, no overflow.
    #[test]
    fn an_enormous_image_fits_whole() {
        let s = a4().turned();
        let r = place(200_000, 20_000, MIN_DPI, &s).unwrap();
        assert!(close(r.width, s.printable.width));
        assert!(close(r.height, r.width / 10.0));
        assert!(inside(&r, &s));
        let tall = place(1, 1_000_000, MIN_DPI, &a4()).unwrap();
        assert!(close(tall.height, a4().printable.height));
        assert!(inside(&tall, &a4()));
    }

    /// A square image keeps the sheet as it is and fills its width.
    #[test]
    fn a_square_image_keeps_the_sheet() {
        let p = pages(&[Item { width: 5000, height: 5000, density: None }], &a4()).unwrap();
        assert_eq!(p[0].sheet, a4());
        assert!(close(p[0].image.width, a4().printable.width));
        assert!(close(p[0].image.height, p[0].image.width));
        let landscape = a4().turned();
        let p = pages(&[Item { width: 5000, height: 5000, density: None }], &landscape).unwrap();
        assert_eq!(p[0].sheet, landscape);
    }

    #[test]
    fn natural_dpi_from_the_file() {
        // None, or a density with no unit: a screen's.
        assert_eq!(natural_dpi(None), 96.0);
        assert_eq!(natural_dpi(Density::new(Unit::Aspect, (2, 1), (1, 1)).as_ref()), 96.0);
        // 72 from a camera or a phone, and anything lower, does not enlarge past 96.
        assert_eq!(natural_dpi(Some(&inch(72))), 96.0);
        assert_eq!(natural_dpi(Some(&inch(1))), 96.0);
        // A scan at 150 or 300 dpi prints at its real size.
        assert_eq!(natural_dpi(Some(&inch(150))), 150.0);
        assert_eq!(natural_dpi(Some(&inch(300))), 300.0);
        // A film scan at 4000 dpi prints as if at 300.
        assert_eq!(natural_dpi(Some(&inch(4000))), 300.0);
        // Per centimetre: 118.11 per cm is 300 per inch.
        let cm = Density::new(Unit::Cm, (11811, 100), (11811, 100));
        assert!((natural_dpi(cm.as_ref()) - 300.0).abs() < 0.01);
        // Two densities (a fax, 204 × 98): the higher, so that no side is enlarged.
        let fax = Density::new(Unit::Inch, (204, 1), (98, 1));
        assert_eq!(natural_dpi(fax.as_ref()), 204.0);
        // Numbers that are not numbers (fields set by hand, past `Density::new`).
        assert_eq!(natural_dpi(Some(&Density { unit: Unit::Inch, x: (0, 0), y: (0, 0) })), 96.0);
        assert_eq!(natural_dpi(Some(&Density { unit: Unit::Inch, x: (300, 0), y: (300, 0) })), 96.0);
        assert_eq!(natural_dpi(Some(&Density { unit: Unit::Inch, x: (0, 1), y: (0, 1) })), 96.0);
    }

    /// An A4 scan at 300 dpi (2480 × 3508) is the size of the paper: it shrinks to the
    /// printable area, whose width it fills.
    #[test]
    fn a_scan_at_300_dpi_fills_the_sheet() {
        let s = a4();
        let p = pages(&[Item { width: 2480, height: 3508, density: Some(inch(300)) }], &s).unwrap();
        assert!(close(p[0].image.width, s.printable.width));
        assert!(inside(&p[0].image, &s));
        // A stamp scanned at 600 dpi, 600 × 600: 2 inches, as at 300 dpi.
        let p = pages(&[Item { width: 600, height: 600, density: Some(inch(600)) }], &s).unwrap();
        assert!(close(p[0].image.width, 144.0));
    }

    /// Wider margins at the bottom and on the left (the printable area off centre): a small
    /// image stays in the middle of the paper.
    #[test]
    fn off_centre_area_small_image_in_the_middle_of_the_paper() {
        let s = Sheet::with_margins(mm(210.0), mm(297.0), mm(3.0), mm(3.0), mm(17.0), mm(10.0));
        let r = place(200, 100, MIN_DPI, &s).unwrap();
        assert!(close(r.x + r.width / 2.0, s.width / 2.0));
        assert!(close(r.y + r.height / 2.0, s.height / 2.0));
        assert!(inside(&r, &s));
    }

    /// The same sheet with a big image: it fills the printable area, which is not centred, and
    /// does not get past it.
    #[test]
    fn off_centre_area_big_image_stays_inside() {
        let s = Sheet::with_margins(mm(210.0), mm(297.0), mm(3.0), mm(3.0), mm(17.0), mm(10.0));
        let r = place(3000, 4000, MIN_DPI, &s).unwrap();
        assert!(close(r.width, s.printable.width));
        assert!(close(r.x, s.printable.x));
        assert!(inside(&r, &s));
        // Tall and thin: the height fills the area from its top, the width is centred on the paper.
        let r = place(1000, 8000, MIN_DPI, &s).unwrap();
        assert!(close(r.height, s.printable.height));
        assert!(close(r.y, s.printable.y));
        assert!(close(r.x + r.width / 2.0, s.width / 2.0));
    }

    /// Centred on the paper the image would cross the wide margin: it moves just enough.
    #[test]
    fn off_centre_area_moves_the_image_just_enough() {
        // 600 × 600 points, printable from 100 to 590 across: an image 400 wide centred on the
        // paper would start at 100, one 450 wide at 75, so it moves to 100.
        let s = Sheet { width: 600.0, height: 600.0, printable: Rect { x: 100.0, y: 10.0, width: 490.0, height: 580.0 } };
        let r = place(600, 300, 96.0, &s).unwrap(); // 450 × 225 points
        assert!(close(r.width, 450.0));
        assert!(close(r.x, 100.0));
        assert!(close(r.y, (600.0 - 225.0) / 2.0));
    }

    /// The turned sheet keeps the larger margin of each pair, whichever way it is turned.
    #[test]
    fn a_turned_sheet_keeps_the_larger_margins() {
        let s = Sheet::with_margins(mm(210.0), mm(297.0), mm(3.0), mm(4.0), mm(17.0), mm(10.0));
        let t = s.turned();
        assert!(close(t.width, mm(297.0)) && close(t.height, mm(210.0)));
        // Top and bottom (3 and 17) go to the sides; left and right (10 and 4) to top and bottom.
        assert!(close(t.printable.x, mm(17.0)));
        assert!(close(t.width - t.printable.right(), mm(17.0)));
        assert!(close(t.printable.y, mm(10.0)));
        assert!(close(t.height - t.printable.bottom(), mm(10.0)));
        // Turned back, the paper is as it was, with the margins that fit both ways.
        let back = t.turned();
        assert!(close(back.width, s.width) && close(back.height, s.height));
        assert!(inside(&back.printable, &s));
    }

    /// Several images: one sheet each, in their order, each turned like its image.
    #[test]
    fn pages_one_an_image_in_order() {
        let items = [
            Item { width: 4000, height: 3000, density: None },
            Item { width: 3000, height: 4000, density: None },
            Item { width: 640, height: 480, density: Some(inch(72)) },
            Item { width: 800, height: 800, density: None },
        ];
        let p = pages(&items, &a4()).unwrap();
        assert_eq!(p.iter().map(|p| p.item).collect::<Vec<_>>(), [0, 1, 2, 3]);
        let o: Vec<_> = p.iter().map(|p| p.sheet.orientation()).collect();
        let (l, v) = (Some(Orientation::Landscape), Some(Orientation::Portrait));
        assert_eq!(o, [l, v, l, v]);
        assert!(close(p[2].image.width, 480.0));
        assert!(p.iter().all(|p| inside(&p.image, &p.sheet)));
        assert_eq!(pages(&[], &a4()), Some(vec![]));
    }

    /// Margins larger than the paper, or a little past its edge (rounding of a driver), are cut to
    /// the paper.
    #[test]
    fn a_printable_area_past_the_paper_is_cut_to_it() {
        let s = Sheet { width: 500.0, height: 700.0, printable: Rect { x: -2.0, y: -2.0, width: 504.0, height: 704.0 } };
        let r = place(5000, 7000, 96.0, &s).unwrap();
        assert!(close(r.x, 0.0) && close(r.y, 0.0));
        assert!(close(r.width, 500.0) && close(r.height, 700.0));
    }

    #[test]
    fn what_cannot_be_placed() {
        let s = a4();
        assert_eq!(place(0, 100, 96.0, &s), None);
        assert_eq!(place(100, 0, 96.0, &s), None);
        assert_eq!(place(100, 100, 0.0, &s), None);
        assert_eq!(place(100, 100, -96.0, &s), None);
        assert_eq!(place(100, 100, f64::NAN, &s), None);
        assert_eq!(place(100, 100, f64::INFINITY, &s), None);
        // Margins that leave nothing.
        let none = Sheet::with_margins(100.0, 100.0, 60.0, 0.0, 60.0, 0.0);
        assert_eq!(place(10, 10, 96.0, &none), None);
        let nan = Sheet::with_margins(f64::NAN, 100.0, 0.0, 0.0, 0.0, 0.0);
        assert_eq!(place(10, 10, 96.0, &nan), None);
        let area_nan = Sheet { width: 100.0, height: 100.0, printable: Rect { x: f64::NAN, y: 0.0, width: 50.0, height: 50.0 } };
        assert_eq!(place(10, 10, 96.0, &area_nan), None);
        // One image that cannot be placed: no pages.
        let items = [Item { width: 10, height: 10, density: None }, Item { width: 0, height: 10, density: None }];
        assert_eq!(pages(&items, &s), None);
    }

    /// A PDF page of `w` × `h` millimetres drawn at 300 dpi, as `print::pdf_pages` gives it.
    fn pdf_page(w: f64, h: f64) -> (u32, u32, f64) {
        let px = |v: f64| (v / MM_PER_INCH * 300.0).round() as u32;
        let (pw, ph) = (px(w), px(h));
        // The density of the pixels over the page's own size, as `pdf_pages::density`.
        let dpi = f64::from(pw.max(ph)) / (w.max(h) / MM_PER_INCH);
        (pw, ph, dpi)
    }

    /// Scaling the place of `page` on `sheet` takes, from the page's natural size.
    fn scale_of(page: (u32, u32, f64), sheet: &Sheet, scaling: PrintScaling) -> f64 {
        let (w, _, dpi) = page;
        let r = place_scaled(page.0, page.1, dpi, sheet, scaling).unwrap();
        r.width / (f64::from(w) / dpi * POINTS_PER_INCH)
    }

    /// An A4 form on A4 paper with 5 mm margins (Piero, 11/12: it came out at 94 %): None prints
    /// it at its true size, on the whole paper, past the printable area; Shrink as an image, to the
    /// printable area (200 / 210, about 95 %); Fit the same, to the printable area.
    #[test]
    fn an_a4_page_on_a4_paper() {
        let s = a4();
        let page = pdf_page(210.0, 297.0);
        let r = place_scaled(page.0, page.1, page.2, &s, PrintScaling::None).unwrap();
        assert!((r.width - s.width).abs() < 0.5 && (r.height - s.height).abs() < 0.5, "{r:?}");
        assert!(r.x.abs() < 0.5 && r.y.abs() < 0.5, "on the paper's corner: {r:?}");
        assert!(!inside(&r, &s), "past the printer's margins");
        assert!((scale_of(page, &s, PrintScaling::None) - 1.0).abs() < 1e-3);
        let shrunk = place_scaled(page.0, page.1, page.2, &s, PrintScaling::Shrink).unwrap();
        assert!((shrunk.width - s.printable.width).abs() < 1e-6 && inside(&shrunk, &s), "{shrunk:?}");
        assert!((scale_of(page, &s, PrintScaling::Shrink) - 200.0 / 210.0).abs() < 1e-3);
        assert_eq!(shrunk, place(page.0, page.1, page.2, &s).unwrap(), "Shrink is the place of an image");
        let fit = place_scaled(page.0, page.1, page.2, &s, PrintScaling::Fit).unwrap();
        assert!((fit.width - s.printable.width).abs() < 1e-6 && inside(&fit, &s), "{fit:?}");
    }

    /// An A5 page on A4 paper: its true size, centred on the paper, with None and Shrink; Fit
    /// makes it larger, to the printable area.
    #[test]
    fn an_a5_page_on_a4_paper() {
        let s = a4();
        let page = pdf_page(148.0, 210.0);
        for scaling in [PrintScaling::None, PrintScaling::Shrink] {
            let r = place_scaled(page.0, page.1, page.2, &s, scaling).unwrap();
            assert!((r.width - mm(148.0)).abs() < 0.5 && (r.height - mm(210.0)).abs() < 0.5, "{scaling:?}: {r:?}");
            assert!((r.x + r.width / 2.0 - s.width / 2.0).abs() < 1e-6);
            assert!((r.y + r.height / 2.0 - s.height / 2.0).abs() < 1e-6);
            assert!(inside(&r, &s));
        }
        let fit = place_scaled(page.0, page.1, page.2, &s, PrintScaling::Fit).unwrap();
        assert!(scale_of(page, &s, PrintScaling::Fit) > 1.3, "{fit:?}");
        assert!((fit.width - s.printable.width).abs() < 1e-6, "as wide as the printable area: {fit:?}");
        assert!((fit.x + fit.width / 2.0 - s.width / 2.0).abs() < 1e-6);
        assert!(inside(&fit, &s));
    }

    /// An A3 page on A4 paper: None makes it smaller, to the paper (about 71 %), centred on it;
    /// Shrink and Fit to the printable area. On the sheet turned like it, as `page` does.
    #[test]
    fn an_a3_page_on_a4_paper() {
        let s = a4();
        let page = pdf_page(297.0, 420.0);
        let r = place_scaled(page.0, page.1, page.2, &s, PrintScaling::None).unwrap();
        assert!((r.width - s.width).abs() < 0.5, "as wide as the paper: {r:?}");
        assert!(r.height <= s.height + 1e-6);
        assert!((r.y + r.height / 2.0 - s.height / 2.0).abs() < 1e-6);
        for scaling in [PrintScaling::Shrink, PrintScaling::Fit] {
            let r = place_scaled(page.0, page.1, page.2, &s, scaling).unwrap();
            assert!((r.width - s.printable.width).abs() < 1e-6 && inside(&r, &s), "{scaling:?}: {r:?}");
        }
        // Landscape A3 on the A4 sheet turned like it: as wide as the turned paper.
        let it = Item { width: page.1, height: page.0, density: Some(Density { unit: Unit::Inch, x: (300, 1), y: (300, 1) }) };
        let p = page_of(&it, &s, PrintScaling::None);
        assert_eq!(p.sheet.orientation(), Some(Orientation::Landscape));
        assert!((p.image.width - p.sheet.width).abs() < 0.5, "{p:?}");
    }

    fn page_of(it: &Item, s: &Sheet, scaling: PrintScaling) -> Page {
        page(0, it, s, scaling).unwrap()
    }

    /// Whatever the scaling, a place cannot be made of what `place` refuses.
    #[test]
    fn what_cannot_be_placed_scaled() {
        let none = Sheet::with_margins(100.0, 100.0, 60.0, 0.0, 60.0, 0.0);
        for scaling in [PrintScaling::None, PrintScaling::Shrink, PrintScaling::Fit] {
            assert_eq!(place_scaled(0, 100, 96.0, &a4(), scaling), None);
            assert_eq!(place_scaled(100, 100, f64::NAN, &a4(), scaling), None);
            assert_eq!(place_scaled(10, 10, 96.0, &none, scaling), None);
        }
    }

    /// `place_scaled` as it was in 0.80.0 before the print window (PS4), word for word but for
    /// `Fill`, which was not there.
    fn before(width: u32, height: u32, dpi: f64, sheet: &Sheet, scaling: PrintScaling) -> Option<Rect> {
        let area = sheet.area()?;
        if width == 0 || height == 0 || !dpi.is_finite() || dpi <= 0.0 {
            return None;
        }
        let natural = |px: u32| px as f64 / dpi * POINTS_PER_INCH;
        let (w, h) = (natural(width), natural(height));
        let fit = |across: f64, down: f64| (across / w).min(down / h);
        let scale = match scaling {
            PrintScaling::None => fit(sheet.width, sheet.height).min(1.0),
            PrintScaling::Shrink => fit(area.width, area.height).min(1.0),
            PrintScaling::Fit => fit(area.width, area.height),
            PrintScaling::Fill => unreachable!(),
        };
        let (w, h) = (w * scale, h * scale);
        if scaling == PrintScaling::None {
            return Some(Rect { x: (sheet.width - w) / 2.0, y: (sheet.height - h) / 2.0, width: w, height: h });
        }
        let centre = |sheet_len: f64, len: f64, start: f64, end: f64| ((sheet_len - len) / 2.0).min(end - len).max(start);
        let x = centre(sheet.width, w, area.x, area.right());
        let y = centre(sheet.height, h, area.y, area.bottom());
        Some(Rect { x, y, width: w, height: h })
    }

    /// PS4: who printed before the print window gets the same sheets, to the last bit: in the
    /// centre and without a margin, `place_at` (and `place_scaled`, which saving as PDF goes
    /// through too) gives what `place_scaled` gave, the whole picture kept.
    #[test]
    fn centre_without_a_margin_is_as_before() {
        let sheets = [
            a4(),
            a4().turned(),
            Sheet::with_margins(mm(210.0), mm(297.0), 0.0, 0.0, 0.0, 0.0),
            Sheet::with_margins(mm(210.0), mm(297.0), mm(3.0), mm(4.0), mm(17.0), mm(10.0)),
            Sheet::with_margins(mm(100.0), mm(150.0), mm(3.4), mm(3.4), mm(5.1), mm(3.4)),
            Sheet { width: 500.0, height: 700.0, printable: Rect { x: -2.0, y: -2.0, width: 504.0, height: 704.0 } },
            Sheet::with_margins(100.0, 100.0, 60.0, 0.0, 60.0, 0.0),
        ];
        let sizes = [(1, 1), (16, 16), (640, 480), (3000, 4000), (4032, 3024), (2480, 3508), (2481, 3508), (3508, 4961), (200_000, 20_000), (1, 1_000_000), (0, 10)];
        for sheet in &sheets {
            for (w, h) in sizes {
                for dpi in [96.0, 118.11, 299.97, 300.0, 0.0, f64::NAN] {
                    for scaling in [PrintScaling::None, PrintScaling::Shrink, PrintScaling::Fit] {
                        let want = before(w, h, dpi, sheet, scaling);
                        assert_eq!(place_scaled(w, h, dpi, sheet, scaling), want, "{w} × {h} at {dpi}, {scaling:?}, {sheet:?}");
                        assert_eq!(place_at(w, h, dpi, sheet, &Layout::plain(scaling)), want.map(|image| Placed { image, keep: WHOLE }));
                    }
                }
                let it = Item { width: w, height: h, density: Some(inch(150)) };
                let page = page(0, &it, sheet, PrintScaling::Shrink).map(|p| (p.sheet, Placed { image: p.image, keep: WHOLE }));
                assert_eq!(page_at(&it, sheet, &Layout::plain(PrintScaling::Shrink)), page);
            }
        }
    }

    fn at(position: Position, scaling: PrintScaling, margin: f64) -> Layout {
        Layout { scaling, position, margin }
    }

    /// The space left and right of `r` in the area of `s`, and above and below it.
    fn free(r: &Rect, s: &Sheet) -> [f64; 4] {
        let p = &s.printable;
        [r.x - p.x, p.right() - r.right(), r.y - p.y, p.bottom() - r.bottom()]
    }

    /// The nine positions of an image smaller than the sheet, 480 × 360 points: against the edges
    /// of the printable area asked for, further in by the margin, in the middle of the paper the
    /// other ways; as large as in the centre.
    #[test]
    fn nine_positions() {
        // The area off the centre of the paper: 10 mm on the left, 17 at the bottom.
        let s = Sheet::with_margins(mm(210.0), mm(297.0), mm(3.0), mm(3.0), mm(17.0), mm(10.0));
        for scaling in [PrintScaling::None, PrintScaling::Shrink] {
            for margin in [0.0, mm(4.0)] {
                for (i, position) in Position::ALL.into_iter().enumerate() {
                    let p = place_at(640, 480, MIN_DPI, &s, &at(position, scaling, margin)).unwrap();
                    let r = p.image;
                    assert_eq!(p.keep, WHOLE);
                    assert!(close(r.width, 480.0) && close(r.height, 360.0), "{position:?}: {r:?}");
                    let [left, right, above, below] = free(&r, &s);
                    match i % 3 {
                        0 => assert!(close(left, margin), "{position:?}, {scaling:?}: {left}"),
                        1 => assert!(close(r.x + r.width / 2.0, s.width / 2.0), "{position:?}, {scaling:?}: {r:?}"),
                        _ => assert!(close(right, margin), "{position:?}, {scaling:?}: {right}"),
                    }
                    match i / 3 {
                        0 => assert!(close(above, margin), "{position:?}, {scaling:?}: {above}"),
                        1 => assert!(close(r.y + r.height / 2.0, s.height / 2.0), "{position:?}, {scaling:?}: {r:?}"),
                        _ => assert!(close(below, margin), "{position:?}, {scaling:?}: {below}"),
                    }
                }
            }
        }
    }

    /// The margin takes from the area `Shrink` and `Fit` have, on every side, and a position moves
    /// what is left only the way there is room.
    #[test]
    fn the_margin_makes_the_area_smaller() {
        let s = a4();
        let m = mm(10.0);
        for scaling in [PrintScaling::Shrink, PrintScaling::Fit] {
            for (position, above) in [(Position::Top, m), (Position::Centre, f64::NAN), (Position::BottomRight, f64::NAN)] {
                let r = place_at(3000, 4000, MIN_DPI, &s, &at(position, scaling, m)).unwrap().image;
                assert!(close(r.width, s.printable.width - 2.0 * m), "{scaling:?}, {position:?}: {r:?}");
                let [left, right, up, down] = free(&r, &s);
                assert!(close(left, m) && close(right, m) && up >= m - 1e-9 && down >= m - 1e-9);
                assert!(above.is_nan() || close(up, above));
                assert!(position != Position::BottomRight || close(down, m));
            }
        }
        // `Fit` makes a small one larger up to the margin.
        let r = place_at(64, 48, MIN_DPI, &s, &at(Position::Bottom, PrintScaling::Fit, m)).unwrap().image;
        assert!(close(r.width, s.printable.width - 2.0 * m) && close(free(&r, &s)[3], m));
    }

    /// The true size stays the true size: the margin and the position only move the page; one
    /// longer than the area goes past it by as little as it can, never past the paper.
    #[test]
    fn a_true_size_is_only_moved() {
        let s = a4();
        // A4 on A4: nowhere to go, whatever is asked.
        let page = pdf_page(210.0, 297.0);
        for position in Position::ALL {
            let r = place_at(page.0, page.1, page.2, &s, &at(position, PrintScaling::None, mm(20.0))).unwrap().image;
            assert!((r.width - s.width).abs() < 0.5 && r.x.abs() < 0.5 && r.y.abs() < 0.5, "{position:?}: {r:?}");
            assert!(r.x >= -1e-9 && r.right() <= s.width + 1e-9 && r.y >= -1e-9 && r.bottom() <= s.height + 1e-9, "{position:?}: {r:?}");
        }
        // 206 mm wide, more than the 200 printable, and 100 mm high: against the edge of the paper
        // across, against that of the area down.
        let page = pdf_page(206.0, 100.0);
        for (position, x) in [(Position::TopLeft, 4.0), (Position::TopRight, 0.0), (Position::Top, 2.0)] {
            let r = place_at(page.0, page.1, page.2, &s, &at(position, PrintScaling::None, 0.0)).unwrap().image;
            assert!((r.x - mm(x)).abs() < 0.5 && close(r.y, mm(5.0)), "{position:?}: {r:?}");
        }
    }

    /// `Fill`: the area covered whole, by a picture larger or smaller than it; what stays has the
    /// area's shape, and comes from the side the position says.
    #[test]
    fn fill_covers_the_area() {
        let s = a4();
        for margin in [0.0, mm(10.0)] {
            // Four times as wide as high, cut at the sides, and as high as wide, cut above and below.
            for (w, h, across) in [(4000, 1000, true), (1000, 4000, false), (40, 10, true)] {
                for (i, position) in Position::ALL.into_iter().enumerate() {
                    let p = place_at(w, h, MIN_DPI, &s, &at(position, PrintScaling::Fill, margin)).unwrap();
                    assert!(free(&p.image, &s).iter().all(|f| close(*f, margin)), "{position:?}: {p:?}");
                    let (kw, kh) = (p.keep.width * f64::from(w), p.keep.height * f64::from(h));
                    assert!(close(kw / kh, p.image.width / p.image.height), "out of shape, {position:?}: {p:?}");
                    let (start, len, whole, place) = if across { (p.keep.x, p.keep.width, p.keep.height, i % 3) } else { (p.keep.y, p.keep.height, p.keep.width, i / 3) };
                    assert!(len < 1.0 && close(whole, 1.0), "{position:?}: {p:?}");
                    assert!(close(start, (1.0 - len) * place as f64 / 2.0), "{position:?}: {p:?}");
                }
            }
        }
        // The area's own shape: nothing cut.
        let p = place_at(2000, 2870, MIN_DPI, &s, &at(Position::TopLeft, PrintScaling::Fill, 0.0)).unwrap();
        assert!(close(p.keep.width, 1.0) && close(p.keep.height, 1.0), "{p:?}");
    }

    /// The paper chosen afterwards is smaller than the one of the preview: the same choices on it;
    /// a margin with no room there still leaves something, one that is no number is none.
    #[test]
    fn the_same_choices_on_a_smaller_sheet() {
        let small = Sheet::with_margins(mm(100.0), mm(150.0), mm(5.0), mm(5.0), mm(5.0), mm(5.0));
        for scaling in [PrintScaling::None, PrintScaling::Shrink, PrintScaling::Fit, PrintScaling::Fill] {
            for margin in [mm(10.0), mm(60.0), f64::MAX] {
                let r = place_at(3000, 4000, MIN_DPI, &small, &at(Position::BottomRight, scaling, margin)).unwrap().image;
                assert!(r.width > 1.0 && r.height > 1.0 && r.right() <= small.width + 1e-9 && r.bottom() <= small.height + 1e-9, "{scaling:?}, {margin}: {r:?}");
                assert!(scaling == PrintScaling::None || inside(&r, &small));
            }
            for margin in [f64::NAN, f64::INFINITY, -5.0] {
                assert_eq!(place_at(300, 400, MIN_DPI, &small, &at(Position::Top, scaling, margin)), place_at(300, 400, MIN_DPI, &small, &at(Position::Top, scaling, 0.0)));
            }
            assert_eq!(place_at(0, 10, MIN_DPI, &small, &at(Position::Top, scaling, 0.0)), None);
        }
    }

    /// The paper of a print, kept upright in its own millimetres, and the sheet made of it again.
    #[test]
    fn the_paper_of_a_print() {
        let s = Sheet::with_margins(mm(210.0), mm(297.0), mm(3.0), mm(4.0), mm(17.0), mm(10.0));
        let paper = Paper::of(&s);
        assert_eq!(paper, Paper { width: 210.0, height: 297.0, margins: [3.0, 4.0, 17.0, 10.0] });
        assert_eq!(paper.sheet(), s);
        // Chosen landscape (Windows): upright, with the wider margin of each pair.
        assert_eq!(Paper::of(&s.turned()), Paper { width: 210.0, height: 297.0, margins: [17.0, 10.0, 17.0, 10.0] });
        // A printable area past the paper: no margin, not one below zero.
        let past = Sheet { width: mm(100.0), height: mm(150.0), printable: Rect { x: -2.0, y: -2.0, width: mm(100.0) + 4.0, height: mm(150.0) + 4.0 } };
        assert_eq!(Paper::of(&past).margins, [0.0; 4]);
        // Until something was printed, and with numbers that make no paper: A4.
        assert_eq!(Paper::default().sheet(), a4());
        for bad in [Paper { width: 0.0, ..paper }, Paper { height: -1.0, ..paper }, Paper { margins: [0.0, -3.0, 0.0, 0.0], ..paper }, Paper { margins: [200.0; 4], ..paper }] {
            assert_eq!(bad.sheet(), a4(), "{bad:?}");
        }
    }
}
