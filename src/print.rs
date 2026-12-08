//! Printing images (#385, feature `print`): what File > Print… and Ctrl + P print, and what the
//! print of each system shares. The image open in the viewer (as shown: its turn, the frame or the
//! page in front) or the images chosen in the grid (the first frame or page), one a sheet, laid out
//! by `print_layout`. The system's part shows its print window and prints: on Linux the desktop's
//! print portal with a PDF (`linux`), on Windows the classic print window (`print_win`). Those parts
//! have one signature, `print_pages`; the commands, the question and the messages are in `app`.

mod app;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
mod pdf;

pub(crate) use app::State;
#[cfg(target_os = "linux")]
pub(crate) use linux::print_pages;
#[cfg(windows)]
pub(crate) use crate::print_win::print_pages;

use image::{Rgb, RgbImage, RgbaImage};

use crate::encode::density::Density;
use crate::print_layout::{Item, POINTS_PER_INCH, Page, Rect, Sheet};
use crate::selection::{Kind, kind};

/// One image to print, as it is to be seen: upright and turned as shown, with the density of its
/// file (`print_layout::natural_dpi`).
pub struct Picture {
    pub pixels: RgbaImage,
    pub density: Option<Density>,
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

/// Above this many images a question comes first: the print window does not say how many sheets.
pub(crate) const MANY: usize = 20;

/// The dots per inch a sheet gets at most: beyond them a photo print shows no more detail, and the
/// file handed to the system only grows.
pub(crate) const PRINT_DPI: f64 = 300.0;

/// Only images print: not videos, sounds, 3D models, CAD drawings, PDFs or folders.
pub(crate) fn printable(path: &str) -> bool {
    // Without the feature pdf a PDF is a picture for ImageMagick; it does not print either way.
    kind(path) == Kind::Picture && !path.to_ascii_lowercase().ends_with(".pdf")
}

/// The files chosen in the grid that print, and how many are left out (folders are not counted:
/// they are not files).
pub(crate) fn split(files: &[String]) -> (Vec<String>, usize) {
    let files: Vec<&String> = files.iter().filter(|p| kind(p) != Kind::Folder).collect();
    let images: Vec<String> = files.iter().filter(|p| printable(p)).map(|p| (*p).clone()).collect();
    let left = files.len() - images.len();
    (images, left)
}

/// The question before printing `n` images (`MANY`).
pub(crate) fn asks(n: usize) -> bool {
    n > MANY
}

/// The sheet of `picture` on paper `sheet`, turned like it, and where the picture goes on it
/// (`print_layout::pages`); `None` for an image with no pixels or a sheet with no printable area.
/// Linux only: Windows places the image on the sheet the printer gives after turning it.
#[cfg_attr(windows, allow(dead_code))]
pub(crate) fn page_for(picture: &Picture, sheet: &Sheet) -> Option<Page> {
    let (width, height) = picture.pixels.dimensions();
    crate::print_layout::pages(&[Item { width, height, density: picture.density }], sheet)?.pop()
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

    /// Only images print; the files left out are counted, the folders are not.
    #[test]
    fn what_prints() {
        for p in ["a.jpg", "b.PNG", "c.heic", "d.gif", "e.tif", "f.cr2", "g.svg", "h.webp"] {
            assert!(printable(p), "{p}");
        }
        for p in ["v.mp4", "s.mp3", "m.stl", "d.dxf", "doc.pdf", "folder/"] {
            assert!(!printable(p), "{p}");
        }
        let (images, left) = split(&s(&["a.jpg", "v.mp4", "folder/", "b.png", "doc.pdf", "m.obj"]));
        assert_eq!(images, s(&["a.jpg", "b.png"]));
        assert_eq!(left, 3);
        assert_eq!(split(&s(&["folder/", "other/"])), (vec![], 0));
    }

    /// The question comes above 20 images, not at 20.
    #[test]
    fn many_images_ask_first() {
        assert!(!asks(1) && !asks(MANY));
        assert!(asks(MANY + 1) && asks(200));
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
        let a4 = Sheet::with_margins(mm(210.0), mm(297.0), mm(5.0), mm(5.0), mm(5.0), mm(5.0));
        let wide = Picture { pixels: RgbaImage::new(4000, 3000), density: None };
        let page = page_for(&wide, &a4).unwrap();
        assert_eq!(page.sheet.orientation(), Some(Orientation::Landscape));
        assert!(page.image.width > page.image.height);
        let tall = Picture { pixels: RgbaImage::new(3000, 4000), density: None };
        assert_eq!(page_for(&tall, &a4).unwrap().sheet, a4);
        assert_eq!(page_for(&Picture { pixels: RgbaImage::new(0, 0), density: None }, &a4), None);
    }

    #[test]
    fn name_in_the_queue() {
        assert_eq!(doc_name(&s(&["photos/beach.jpg"])), "beach.jpg");
        assert_eq!(doc_name(&s(&["a.jpg", "b.jpg"])), "EyeCanSee");
    }
}
