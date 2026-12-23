//! Printing images (#385, feature `print`) and PDFs (PST, with the feature `pdf`): what File >
//! Print… and Ctrl + P print, and what the print of each system shares. The image open in the
//! viewer (as shown: its turn, the frame or the page in front) or the images chosen in the grid
//! (an animation's first frame), one a sheet, laid out by `print_layout`; the pages of a TIFF
//! chosen in the grid one a sheet (`tiff_pages`), and a PDF's, drawn by the PDF engine as images
//! (`pdf_pages`), in the order of `sheets`. The system's part shows its print window and prints: on
//! Linux the desktop's print portal with a PDF (`linux`), the printer's margins from CUPS
//! (`cups`), on Windows the classic print window (`print_win`). Those parts have one signature,
//! `print_pages`; the commands, the question and the messages are in `app`.

mod app;
#[cfg(target_os = "linux")]
mod cups;
#[cfg(target_os = "linux")]
mod linux;
#[allow(dead_code)] // Used by the preview and the print window (PS4, parts A, B and C).
mod options;
#[cfg(target_os = "linux")]
mod pdf;
#[cfg(feature = "pdf")]
mod pdf_pages;
#[allow(dead_code)] // Not opened yet (PS4, part C).
mod preview;
mod sheets;
mod tiff_pages;
#[allow(dead_code)] // Not opened yet (PS4, part C).
mod window;

pub(crate) use app::{Job, State, Stop};
#[cfg(all(test, feature = "pdf"))]
pub(crate) use app::tests::prints_say_why;
#[cfg(target_os = "linux")]
pub(crate) use linux::{print_pages, temp_prefix};
#[cfg(windows)]
pub(crate) use crate::print_win::print_pages;

use image::{Rgb, RgbImage, RgbaImage};

use crate::encode::density::Density;
use crate::print_layout::{Item, Layout, POINTS_PER_INCH, Placed, Rect, Sheet, WHOLE};
use crate::selection::{Kind, kind};

/// The texts that say what prints: where PDFs print too (feature `pdf`) they name them, otherwise
/// they stay those of the images only (PST, `bozze/stampa-pdf-testi.md` in the notes).
#[cfg(feature = "pdf")]
pub(crate) mod text {
    pub(crate) const ABOUT: &str = "menu-print-about-pdf";
    pub(crate) const OFF: &str = "print-off-pdf";
    pub(crate) const NOTHING: &str = "print-nothing-pdf";
    pub(crate) const SKIPPED: &str = "print-skipped-pdf";
    pub(crate) const MANY: &str = "print-many-confirm-pdf";
    pub(crate) const UNREADABLE: &str = "print-unreadable-pdf";
    /// A PDF without the PDF engine: the viewer's own text.
    pub(crate) const NO_ENGINE: &str = "pdf-engine-missing";
    /// A PDF where the PDF engine does not start for want of protection: the viewer's text too.
    #[cfg(feature = "pdf")]
    pub(crate) const UNSAFE: &str = crate::pdf_engine::UNSAFE;
    /// A PDF whose owner forbids printing, in the viewer; those left out of the grid's print.
    pub(crate) const DENIED: &str = "print-off-denied";
    pub(crate) const SKIPPED_DENIED: &str = "print-skipped-denied";
    /// A PDF that asks a password not given, in the viewer: its own text; those left out of the
    /// grid's print.
    pub(crate) const LOCKED: &str = "pdf-error-password";
    pub(crate) const SKIPPED_LOCKED: &str = "print-skipped-locked";
    /// A PDF without pages printed alone; those left out of a print with other files (D5).
    pub(crate) const EMPTY: &str = "print-off-empty";
    pub(crate) const SKIPPED_EMPTY: &str = "print-skipped-empty";
}

#[cfg(not(feature = "pdf"))]
pub(crate) mod text {
    pub(crate) const ABOUT: &str = "menu-print-about";
    pub(crate) const OFF: &str = "print-off";
    pub(crate) const NOTHING: &str = "print-nothing";
    pub(crate) const SKIPPED: &str = "print-skipped";
    pub(crate) const MANY: &str = "print-many-confirm";
    pub(crate) const UNREADABLE: &str = "print-unreadable";
    pub(crate) const NO_ENGINE: &str = "pdf-engine-missing";
    pub(crate) const DENIED: &str = "print-off-denied";
    pub(crate) const SKIPPED_DENIED: &str = "print-skipped-denied";
    /// A PDF that asks a password not given, in the viewer: its own text; those left out of the
    /// grid's print.
    pub(crate) const LOCKED: &str = "pdf-error-password";
    pub(crate) const SKIPPED_LOCKED: &str = "print-skipped-locked";
    /// A PDF without pages printed alone; those left out of a print with other files (D5).
    pub(crate) const EMPTY: &str = "print-off-empty";
    pub(crate) const SKIPPED_EMPTY: &str = "print-skipped-empty";
}

/// One image to print, as it is to be seen: upright and turned as shown, with the density of its
/// file (`print_layout::natural_dpi`).
pub struct Picture {
    pub pixels: RgbaImage,
    pub density: Option<Density>,
    /// How it goes on the sheet (`print_layout::place_at`): its scaling, an image's or a PDF
    /// page's, its position and the margin, as last chosen (`options::Choices::layout`).
    pub layout: Layout,
}

/// How a print went (`print_pages`).
#[derive(Debug, PartialEq)]
pub enum Outcome {
    /// Cancel in the system's print window: nothing is said.
    Cancelled,
    /// Windows has no printer at all (`print-no-printer`).
    #[cfg_attr(not(windows), allow(dead_code))]
    NoPrinter,
    /// The desktop offers no print window (`print-no-portal`): Linux without the print portal.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    NoPortal,
    /// `pages` sheets handed to the system; `unreadable` images could not be read and are not among them.
    Printed { pages: usize, unreadable: usize },
    /// Anything else, with the detail (`print-failed`).
    Failed(String),
}

/// Above this many sheets (images and pages of TIFFs and PDFs) a question comes first: the print window does
/// not say how many sheets.
pub(crate) const MANY: usize = 20;

/// Above this many sheets the question is the one of a long print (`print-long-confirm`, Piero,
/// 9/12): 615 pages made a PDF of 762 MB and up to 2.6 GB of memory.
pub(crate) const LONG: usize = 200;

/// The dots per inch a sheet gets at most: beyond them a photo print shows no more detail, and the
/// file handed to the system only grows.
pub(crate) const PRINT_DPI: f64 = 300.0;

/// The images that print: not videos, sounds, 3D models, CAD drawings, PDFs (whose pages print
/// apart, `sheets`) or folders.
pub(crate) fn printable(path: &str) -> bool {
    // Without the feature pdf a PDF is a picture for ImageMagick; it does not print either way.
    kind(path) == Kind::Picture && !path.to_ascii_lowercase().ends_with(".pdf")
}

/// The question before printing `n` sheets (a Fluent id): none up to `MANY`, the one of many
/// sheets up to `LONG`, the one of a long print above; never both (Piero, 9/12).
pub(crate) fn question(n: usize) -> Option<&'static str> {
    match n {
        _ if n > LONG => Some("print-long-confirm"),
        _ if n > MANY => Some(text::MANY),
        _ => None,
    }
}

/// The sheet of `picture` on paper `sheet`, turned like it, and where the picture goes on it
/// (`print_layout::page_at`, with the picture's layout); `None` for an image with no pixels or a
/// sheet with no printable area.
/// Linux only: Windows places the image on the sheet the printer gives after turning it.
#[cfg_attr(windows, allow(dead_code))]
pub(crate) fn page_for(picture: &Picture, sheet: &Sheet) -> Option<(Sheet, Placed)> {
    let (width, height) = picture.pixels.dimensions();
    crate::print_layout::page_at(&Item { width, height, density: picture.density }, sheet, &picture.layout)
}

/// The part `keep` of `pixels` (`Placed::keep`), to the nearest pixel and at least one: what goes
/// past the sheet with `Fill` is cut off before the picture is reduced and handed to the system.
pub(crate) fn cut(pixels: RgbaImage, keep: &Rect) -> RgbaImage {
    let (width, height) = pixels.dimensions();
    if *keep == WHOLE || width == 0 || height == 0 {
        return pixels;
    }
    let span = |start: f64, len: f64, px: u32| {
        let at = |v: f64| (v * f64::from(px)).round() as u32;
        let from = at(start).min(px - 1);
        (from, at(start + len).clamp(from + 1, px) - from)
    };
    let ((x, w), (y, h)) = (span(keep.x, keep.width, width), span(keep.y, keep.height, height));
    image::imageops::crop_imm(&pixels, x, y, w, h).to_image()
}

/// `pixels` no larger than `PRINT_DPI` on `rect` (points on the sheet, the image's proportions):
/// a large photo on a sheet is reduced, a small image keeps its pixels.
pub(crate) fn reduced(pixels: RgbaImage, rect: &Rect) -> RgbaImage {
    let side = (rect.width.max(rect.height) / POINTS_PER_INCH * PRINT_DPI).ceil();
    if !side.is_finite() || side < 1.0 || pixels.width().max(pixels.height()) as f64 <= side {
        return pixels;
    }
    crate::reduce::fit(&image::DynamicImage::ImageRgba8(pixels), side as u32)
}

/// `pixels` on white paper: what is transparent shows the sheet.
pub(crate) fn on_white(pixels: &RgbaImage) -> RgbImage {
    let mut out = RgbImage::new(pixels.width(), pixels.height());
    for (o, p) in out.pixels_mut().zip(pixels.pixels()) {
        let a = u32::from(p[3]);
        let mix = |c: u8| ((u32::from(c) * a + 255 * (255 - a) + 127) / 255) as u8;
        *o = Rgb([mix(p[0]), mix(p[1]), mix(p[2])]);
    }
    out
}

/// The name of the print in the system's queue: the file's name for one image, the program's for more.
pub(crate) fn doc_name(paths: &[String]) -> String {
    match paths {
        [one] => crate::source::name(one).to_string(),
        _ => "EyeCanSee".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|p| p.to_string()).collect()
    }

    /// Only images print as images; PDFs print their pages (`sheets`).
    #[test]
    fn what_prints() {
        for p in ["a.jpg", "b.PNG", "c.heic", "d.gif", "e.tif", "f.cr2", "g.svg", "h.webp"] {
            assert!(printable(p), "{p}");
        }
        for p in ["v.mp4", "s.mp3", "m.stl", "d.dxf", "doc.pdf", "doc.PDF", "folder/"] {
            assert!(!printable(p), "{p}");
        }
    }

    /// The question comes above 20 sheets, not at 20; above 200 the one of a long print only.
    #[test]
    fn many_images_ask_first() {
        assert_eq!((question(1), question(20)), (None, None));
        assert_eq!((question(21), question(200)), (Some(text::MANY), Some(text::MANY)));
        assert_eq!((question(201), question(615)), (Some("print-long-confirm"), Some("print-long-confirm")));
    }

    /// A photo larger than 300 dpi on its rectangle is reduced to it; a small one keeps its pixels.
    #[test]
    fn reduced_to_300_dpi() {
        // 2 × 1.5 inches: 600 × 450 pixels at 300 dpi.
        let rect = Rect { x: 0.0, y: 0.0, width: 144.0, height: 108.0 };
        let big = reduced(RgbaImage::new(4000, 3000), &rect);
        assert_eq!(big.dimensions(), (600, 450));
        let small = reduced(RgbaImage::new(300, 225), &rect);
        assert_eq!(small.dimensions(), (300, 225));
        // Portrait: the long side is the height.
        let tall = Rect { x: 0.0, y: 0.0, width: 108.0, height: 144.0 };
        assert_eq!(reduced(RgbaImage::new(3000, 4000), &tall).dimensions(), (450, 600));
    }

    /// Transparent shows the white of the paper, opaque stays as it is, half and half mixes.
    #[test]
    fn transparency_on_white() {
        let mut px = RgbaImage::new(3, 1);
        px.put_pixel(0, 0, image::Rgba([0, 0, 0, 0]));
        px.put_pixel(1, 0, image::Rgba([10, 20, 30, 255]));
        px.put_pixel(2, 0, image::Rgba([0, 0, 0, 128]));
        let out = on_white(&px);
        assert_eq!(out.get_pixel(0, 0), &Rgb([255, 255, 255]));
        assert_eq!(out.get_pixel(1, 0), &Rgb([10, 20, 30]));
        assert_eq!(out.get_pixel(2, 0), &Rgb([127, 127, 127]));
    }

    /// The page of a picture: the sheet turned like it, the picture inside the printable area.
    #[test]
    fn page_of_a_picture() {
        use crate::print_layout::{Orientation, mm};
        use crate::settings::PrintScaling;
        let a4 = Sheet::with_margins(mm(210.0), mm(297.0), mm(5.0), mm(5.0), mm(5.0), mm(5.0));
        let wide = Picture { pixels: RgbaImage::new(4000, 3000), density: None, layout: Layout::plain(PrintScaling::Shrink) };
        let (sheet, placed) = page_for(&wide, &a4).unwrap();
        assert_eq!(sheet.orientation(), Some(Orientation::Landscape));
        assert!(placed.image.width > placed.image.height);
        let tall = Picture { pixels: RgbaImage::new(3000, 4000), density: None, layout: Layout::plain(PrintScaling::Shrink) };
        assert_eq!(page_for(&tall, &a4).unwrap().0, a4);
        assert_eq!(page_for(&Picture { pixels: RgbaImage::new(0, 0), density: None, layout: Layout::plain(PrintScaling::Shrink) }, &a4), None);
    }

    #[test]
    fn name_in_the_queue() {
        assert_eq!(doc_name(&s(&["photos/beach.jpg"])), "beach.jpg");
        assert_eq!(doc_name(&s(&["a.jpg", "b.jpg"])), "EyeCanSee");
    }

    /// What `Fill` leaves out is cut off to the nearest pixel, from the side the position says; the
    /// whole picture is not touched, and a part thinner than a pixel is one.
    #[test]
    fn cut_to_what_goes_on_the_sheet() {
        let px = RgbaImage::from_fn(10, 4, |x, y| image::Rgba([x as u8, y as u8, 0, 255]));
        let keep = |x, width| Rect { x, y: 0.0, width, height: 1.0 };
        assert_eq!(cut(px.clone(), &WHOLE), px);
        for (part, first) in [(keep(0.0, 0.4), 0), (keep(0.3, 0.4), 3), (keep(0.6, 0.4), 6)] {
            let got = cut(px.clone(), &part);
            assert_eq!((got.dimensions(), got.get_pixel(0, 3)), ((4, 4), &image::Rgba([first, 3, 0, 255])));
        }
        assert_eq!(cut(px.clone(), &keep(1.0, 0.0001)).dimensions(), (1, 4));
        assert_eq!(cut(px.clone(), &Rect { x: 0.0, y: 0.5, width: 1.0, height: 0.5 }).get_pixel(0, 0), &image::Rgba([0, 2, 0, 255]));
        assert_eq!(cut(RgbaImage::new(0, 0), &keep(0.0, 0.5)).dimensions(), (0, 0));
    }
}
