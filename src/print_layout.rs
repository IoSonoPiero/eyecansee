//! Printing (#385, feature `print`): where an image goes on a sheet of paper, without the
//! interface and without the system's print calls, which come with the print windows of Linux
//! (the print portal) and of Windows. The "simple print": one image a sheet, the sheet turned like
//! the image, the whole image inside the area the printer can print on, never cut and never
//! enlarged past its natural size, centred.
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
#![cfg_attr(windows, allow(dead_code))]

use crate::encode::density::{Density, Unit};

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

/// Where an image of `width` × `height` pixels goes on `sheet`, printed at `dpi` (see
/// `natural_dpi`): at its natural size, or smaller to fit the printable area whole; centred on
/// the sheet, then moved just as far as it takes to be inside the printable area, so that with
/// a wider margin on one side a small image still sits in the middle of the paper. `None` for an
/// image with no pixels, a density that is not a number above zero or a sheet with no printable
/// area.
pub fn place(width: u32, height: u32, dpi: f64, sheet: &Sheet) -> Option<Rect> {
    let area = sheet.area()?;
    if width == 0 || height == 0 || !dpi.is_finite() || dpi <= 0.0 {
        return None;
    }
    let natural = |px: u32| px as f64 / dpi * POINTS_PER_INCH;
    let (w, h) = (natural(width), natural(height));
    let scale = (area.width / w).min(area.height / h).min(1.0);
    let (w, h) = (w * scale, h * scale);
    // The rounding of the scale can leave the image a hair larger than the area: the clamp
    // takes the area's edge first.
    let centre = |sheet_len: f64, len: f64, start: f64, end: f64| {
        ((sheet_len - len) / 2.0).min(end - len).max(start)
    };
    let x = centre(sheet.width, w, area.x, area.right());
    let y = centre(sheet.height, h, area.y, area.bottom());
    Some(Rect { x, y, width: w, height: h })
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
pub fn pages(items: &[Item], sheet: &Sheet) -> Option<Vec<Page>> {
    items
        .iter()
        .enumerate()
        .map(|(i, it)| {
            let want = orientation(it.width, it.height);
            let turn = want.is_some() && sheet.orientation().is_some() && want != sheet.orientation();
            let sheet = if turn { sheet.turned() } else { *sheet };
            let image = place(it.width, it.height, natural_dpi(it.density.as_ref()), &sheet)?;
            Some(Page { item: i, sheet, image })
        })
        .collect()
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
}
