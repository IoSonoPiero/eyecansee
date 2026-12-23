//! Printing on Windows (#385, feature `print`), the part without the system's calls: the sheet as
//! the printer's device context describes it, the image's place on it (`print_layout`) turned into
//! the printer's pixels, the pages chosen in the print window, the image's pixels as GDI takes them.
//! The calls themselves (the print window, GDI) are in `print_win`; this part is compiled on
//! Linux too, for its tests.

use crate::print_layout::{POINTS_PER_INCH, Rect, Sheet};
use crate::settings::PrintScaling;

/// What the printer's device context says of the sheet (`GetDeviceCaps`), in the printer's
/// pixels: the paper, the corner of the area it prints on, that area, the pixels per inch across
/// and down.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Caps {
    pub paper_width: i32,
    pub paper_height: i32,
    pub offset_x: i32,
    pub offset_y: i32,
    pub printable_width: i32,
    pub printable_height: i32,
    pub dpi_x: i32,
    pub dpi_y: i32,
}

/// Where the image is drawn, in the printer's pixels, from the corner of the printable area (the
/// origin of a printer's device context).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Target {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// The sheet in points; `None` for a context that gives no size or no density.
pub fn sheet(c: &Caps) -> Option<Sheet> {
    let sizes = [c.paper_width, c.paper_height, c.printable_width, c.printable_height, c.dpi_x, c.dpi_y];
    if sizes.iter().any(|&v| v <= 0) {
        return None;
    }
    let across = |v: i32| v as f64 * POINTS_PER_INCH / c.dpi_x as f64;
    let down = |v: i32| v as f64 * POINTS_PER_INCH / c.dpi_y as f64;
    let printable = Rect { x: across(c.offset_x), y: down(c.offset_y), width: across(c.printable_width), height: down(c.printable_height) };
    Some(Sheet { width: across(c.paper_width), height: down(c.paper_height), printable })
}

/// `r`, in points on the sheet (`print_layout::place`), in the printer's pixels from the corner of
/// the printable area, kept inside it and at least one pixel wide and high.
pub fn target(r: &Rect, c: &Caps) -> Target {
    // Each edge rounded on its own, from the paper's corner to the printable area's.
    let span = |start: f64, len: f64, dpi: i32, offset: i32, size: i32| {
        let px = |pt: f64| ((pt * dpi as f64 / POINTS_PER_INCH).round() as i64 - offset as i64).clamp(0, size as i64) as i32;
        let (a, b) = (px(start), px(start + len));
        let len = (b - a).max(1);
        (a.min(size - len).max(0), len)
    };
    let (x, width) = span(r.x, r.width, c.dpi_x, c.offset_x, c.printable_width);
    let (y, height) = span(r.y, r.height, c.dpi_y, c.offset_y, c.printable_height);
    Target { x, y, width, height }
}

/// `r` with `scaling` (`print_layout::place_scaled`): a page at its true size (`None`) can cross
/// the printable area, and is drawn where it is, from before the area's corner and past its far
/// edge (the printer leaves out what falls on its margins), rather than squeezed into it as
/// `target` would; the others stay inside, as with `target`.
pub fn target_scaled(r: &Rect, c: &Caps, scaling: PrintScaling) -> Target {
    if scaling != PrintScaling::None {
        return target(r, c);
    }
    let span = |start: f64, len: f64, dpi: i32, offset: i32| {
        let px = |pt: f64| (pt * dpi as f64 / POINTS_PER_INCH).round() as i64 - offset as i64;
        let a = px(start).clamp(i32::MIN as i64, i32::MAX as i64);
        let len = (px(start + len) - a).clamp(1, i32::MAX as i64);
        (a as i32, len as i32)
    };
    let (x, width) = span(r.x, r.width, c.dpi_x, c.offset_x);
    let (y, height) = span(r.y, r.height, c.dpi_y, c.offset_y);
    Target { x, y, width, height }
}

/// The images to print, as indices from 0 of the `count` given: all of them, or those of the
/// ranges of pages typed in the print window (from 1, both ends included). In the order typed,
/// each once; a range given backwards counts the same; pages past `count` are left out.
pub fn chosen(ranges: Option<&[(u32, u32)]>, count: usize) -> Vec<usize> {
    let Some(ranges) = ranges else { return (0..count).collect() };
    let mut out = Vec::new();
    for &(a, b) in ranges {
        let (from, to) = (a.min(b).max(1) as usize, (a.max(b) as usize).min(count));
        for page in from..=to {
            if !out.contains(&(page - 1)) {
                out.push(page - 1);
            }
        }
    }
    out
}

/// The pixels of an RGB image `width` pixels wide (laid on white by `print::on_white`) as a GDI
/// bitmap of 32 bits (blue, green, red, unused), bottom row first as GDI keeps bitmaps unless told
/// otherwise.
pub fn bitmap_rows(rgb: &[u8], width: usize) -> Vec<u8> {
    if width == 0 {
        return Vec::new();
    }
    rgb.chunks_exact(width * 3).rev().flat_map(|row| row.as_chunks::<3>().0).flat_map(|&[r, g, b]| [b, g, r, 0]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::print_layout::{MIN_DPI, mm, place};

    /// "Microsoft Print to PDF"-like: A4 portrait at 600 dpi, 4 mm margins (95 pixels).
    fn a4_600() -> Caps {
        Caps {
            paper_width: 4960,
            paper_height: 7016,
            offset_x: 95,
            offset_y: 95,
            printable_width: 4770,
            printable_height: 6826,
            dpi_x: 600,
            dpi_y: 600,
        }
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }

    #[test]
    fn print_win_sheet_from_the_device_context() {
        let s = sheet(&a4_600()).unwrap();
        assert!(close(s.width, 4960.0 * 72.0 / 600.0));
        assert!(close(s.height, 7016.0 * 72.0 / 600.0));
        assert!((s.width - mm(210.0)).abs() < 0.1);
        assert!(close(s.printable.x, 95.0 * 72.0 / 600.0));
        assert!(close(s.printable.width, 4770.0 * 72.0 / 600.0));
        // Different densities across and down (a fax-like 204 × 98).
        let fax = Caps { dpi_x: 204, dpi_y: 98, paper_width: 1728, paper_height: 1145, ..a4_600() };
        let s = sheet(&fax).unwrap();
        assert!(close(s.width, 1728.0 * 72.0 / 204.0));
        assert!(close(s.height, 1145.0 * 72.0 / 98.0));
        assert!(close(s.printable.y, 95.0 * 72.0 / 98.0));
    }

    #[test]
    fn print_win_sheet_from_a_context_with_nothing() {
        assert_eq!(sheet(&Caps { dpi_x: 0, ..a4_600() }), None);
        assert_eq!(sheet(&Caps { dpi_y: -1, ..a4_600() }), None);
        assert_eq!(sheet(&Caps { paper_width: 0, ..a4_600() }), None);
        assert_eq!(sheet(&Caps { printable_height: 0, ..a4_600() }), None);
    }

    /// A big portrait image on A4: as wide as the printable area, which in the printer's pixels starts
    /// at 0 and is `printable_width` wide; centred down the sheet.
    #[test]
    fn print_win_target_of_a_big_image() {
        let c = a4_600();
        let s = sheet(&c).unwrap();
        let r = place(3000, 4000, MIN_DPI, &s).unwrap();
        let t = target(&r, &c);
        assert_eq!((t.x, t.width), (0, 4770));
        assert_eq!(t.height, 6360);
        // Centred on the paper: as much paper above as below.
        let top = t.y + c.offset_y;
        let bottom = c.paper_height - top - t.height;
        assert!((top - bottom).abs() <= 1);
    }

    /// A small image, 640 × 480 at 96 dpi: 6⅔ × 5 inches, 4000 × 3000 pixels at 600 dpi, in the
    /// middle of the paper.
    #[test]
    fn print_win_target_of_a_small_image() {
        let c = a4_600();
        let r = place(640, 480, MIN_DPI, &sheet(&c).unwrap()).unwrap();
        let t = target(&r, &c);
        assert_eq!((t.width, t.height), (4000, 3000));
        assert_eq!(t.x, (4960 - 4000) / 2 - 95);
        assert_eq!(t.y, (7016 - 3000) / 2 - 95);
    }

    /// Rounding at the edges never takes the image out of the printable area, nor to nothing.
    #[test]
    fn print_win_target_stays_inside() {
        let c = a4_600();
        let s = sheet(&c).unwrap();
        let past = Rect { x: s.printable.x - 1.0, y: s.printable.y - 1.0, width: s.width, height: s.height };
        let t = target(&past, &c);
        assert_eq!((t.x, t.y, t.width, t.height), (0, 0, 4770, 6826));
        let tiny = Rect { x: 100.0, y: 100.0, width: 0.01, height: 0.01 };
        let t = target(&tiny, &c);
        assert_eq!((t.width, t.height), (1, 1));
    }

    /// An A4 PDF page at its true size (Print scaling None) on A4 paper: drawn on the whole paper,
    /// from before the corner of the printable area, as large as the paper; the printer leaves out
    /// what falls on its margins. With Shrink and Fit it stays inside, as an image.
    #[test]
    fn print_win_target_of_a_page_at_its_true_size() {
        use crate::print_layout::place_scaled;
        let c = a4_600();
        let s = sheet(&c).unwrap();
        // 2480 × 3508 pixels at 300 dpi: an A4 page drawn by the PDF engine.
        let r = place_scaled(2480, 3508, 300.0, &s, PrintScaling::None).unwrap();
        let t = target_scaled(&r, &c, PrintScaling::None);
        assert!((t.x + 95).abs() <= 1 && (t.y + 95).abs() <= 1, "{t:?}");
        assert!((t.width - 4960).abs() <= 2 && (t.height - 7016).abs() <= 2, "{t:?}");
        for scaling in [PrintScaling::Shrink, PrintScaling::Fit] {
            let r = place_scaled(2480, 3508, 300.0, &s, scaling).unwrap();
            let t = target_scaled(&r, &c, scaling);
            assert_eq!(t, target(&r, &c), "{scaling:?}");
            assert_eq!((t.x, t.width), (0, 4770));
        }
    }

    #[test]
    fn print_win_pages_chosen() {
        assert_eq!(chosen(None, 3), [0, 1, 2]);
        assert_eq!(chosen(None, 0), Vec::<usize>::new());
        assert_eq!(chosen(Some(&[(2, 3)]), 5), [1, 2]);
        assert_eq!(chosen(Some(&[(4, 4), (1, 2)]), 5), [3, 0, 1]);
        // Backwards, overlapping, past the end, page 0.
        assert_eq!(chosen(Some(&[(3, 1)]), 5), [0, 1, 2]);
        assert_eq!(chosen(Some(&[(1, 3), (2, 4)]), 5), [0, 1, 2, 3]);
        assert_eq!(chosen(Some(&[(4, 9)]), 5), [3, 4]);
        assert_eq!(chosen(Some(&[(0, 1)]), 5), [0]);
        assert_eq!(chosen(Some(&[(7, 9)]), 5), Vec::<usize>::new());
        assert_eq!(chosen(Some(&[]), 5), Vec::<usize>::new());
    }

    #[test]
    fn print_win_bitmap_rows() {
        // Two rows: red, white; blue, a colour.
        let rgb = [255, 0, 0, 255, 255, 255, 0, 0, 255, 10, 20, 30];
        let out = bitmap_rows(&rgb, 2);
        assert_eq!(out.len(), 16);
        // The bottom row first: blue (blue 255, green 0, red 0), then the colour.
        assert_eq!(out[0..8], [255, 0, 0, 0, 30, 20, 10, 0]);
        // Then the top row: red, white.
        assert_eq!(out[8..16], [0, 0, 255, 0, 255, 255, 255, 0]);
        assert!(bitmap_rows(&[], 0).is_empty());
    }

    /// The nine positions of the print window (PS4), in the printer's pixels: against the edges of
    /// the printable area, 0 and its far side; with `Fill` all of it. A page at its true size as
    /// large as the paper stays where it is.
    #[test]
    fn print_win_target_in_the_nine_positions() {
        use crate::print_layout::{Layout, Position, place_at};
        let c = a4_600();
        let s = sheet(&c).unwrap();
        let go = |w, h, dpi, scaling, position| {
            let placed = place_at(w, h, dpi, &s, &Layout { scaling, position, margin: 0.0 }).unwrap();
            target_scaled(&placed.image, &c, scaling)
        };
        for (i, position) in Position::ALL.into_iter().enumerate() {
            for scaling in [PrintScaling::None, PrintScaling::Shrink] {
                let t = go(640, 480, MIN_DPI, scaling, position);
                let want = ([0, 385, 770][i % 3], [0, 1913, 3826][i / 3]);
                assert!((t.x - want.0).abs() <= 1 && (t.y - want.1).abs() <= 1, "{position:?}, {scaling:?}: {t:?}");
                assert!((t.width - 4000).abs() <= 1 && (t.height - 3000).abs() <= 1, "{t:?}");
            }
            assert_eq!(go(4000, 1000, MIN_DPI, PrintScaling::Fill, position), Target { x: 0, y: 0, width: 4770, height: 6826 });
            let t = go(2480, 3508, 300.0, PrintScaling::None, position);
            assert!((t.x + 95).abs() <= 1 && (t.y + 95).abs() <= 1 && (t.width - 4960).abs() <= 2, "{position:?}: {t:?}");
        }
    }
}
