//! The PDF a print hands to the desktop's print portal on Linux (#385): one image a page, each page
//! the sheet already turned like its image (`print::page_for`), the image a JPEG kept as it is in
//! the file. The portal hands the file to the printer as it is: on GNOME it neither drops the pages
//! not chosen nor turns the sheet (tried on 8/12 with Print to file), so the file is final.

use image::RgbImage;
use krilla::Document;
use krilla::geom::{Size, Transform};
use krilla::image::Image;
use krilla::page::PageSettings;

use super::Picture;
use crate::print_layout::{Placed, Sheet};

/// The quality of the JPEG of each page: at 300 dpi its marks do not show on paper.
const QUALITY: i32 = 92;

pub(super) struct Pdf {
    doc: Document,
    pages: usize,
}

impl Pdf {
    pub(super) fn new() -> Self {
        Pdf { doc: Document::new(), pages: 0 }
    }

    /// `picture` on a page of its own: `paper` turned like it, the picture where `print::page_for`
    /// puts it, cut to what goes on the sheet, at most `print::PRINT_DPI`. The pixels go as soon as they are a JPEG.
    pub(super) fn add(&mut self, picture: Picture, paper: &Sheet) -> Result<(Sheet, Placed), String> {
        let (sheet, placed) = super::page_for(&picture, paper).ok_or("the image does not fit on the paper")?;
        let pixels = super::reduced(super::cut(picture.pixels, &placed.keep), &placed.image);
        let jpeg = jpeg(&super::on_white(&pixels))?;
        drop(pixels);
        let image = Image::from_jpeg(jpeg.into(), true)?;
        let settings = PageSettings::from_wh(sheet.width as f32, sheet.height as f32).ok_or("the size of the paper")?;
        let size = Size::from_wh(placed.image.width as f32, placed.image.height as f32).ok_or("the size of the image")?;
        let mut p = self.doc.start_page_with(settings);
        let mut surface = p.surface();
        surface.push_transform(&Transform::from_translate(placed.image.x as f32, placed.image.y as f32));
        surface.draw_image(image, size);
        surface.pop();
        surface.finish();
        p.finish();
        self.pages += 1;
        Ok((sheet, placed))
    }

    pub(super) fn pages(&self) -> usize {
        self.pages
    }

    /// The file.
    pub(super) fn finish(self) -> Result<Vec<u8>, String> {
        self.doc.finish().map_err(|e| format!("{e:?}"))
    }
}

/// `rgb` as a JPEG, colours at full resolution (4:4:4): text and lines in a screenshot stay sharp.
fn jpeg(rgb: &RgbImage) -> Result<Vec<u8>, String> {
    let mut c = turbojpeg::Compressor::new().map_err(|e| e.to_string())?;
    c.set_quality(QUALITY).map_err(|e| e.to_string())?;
    c.set_subsamp(turbojpeg::Subsamp::None).map_err(|e| e.to_string())?;
    let (width, height) = (rgb.width() as usize, rgb.height() as usize);
    let image = turbojpeg::Image { pixels: rgb.as_raw().as_slice(), width, pitch: width * 3, height, format: turbojpeg::PixelFormat::RGB };
    c.compress_to_vec(image).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use image::{Rgba, RgbaImage};

    use super::*;
    use crate::print_layout::mm;

    /// The media boxes of the pages of `pdf`, in their order, rounded to the point (krilla writes
    /// the page objects as text: `/MediaBox[0 0 841.8898 595.2756]`).
    fn media_boxes(pdf: &[u8]) -> Vec<(i64, i64)> {
        let text = String::from_utf8_lossy(pdf);
        text.match_indices("/MediaBox[")
            .map(|(i, m)| {
                let rest = &text[i + m.len()..];
                let n: Vec<f64> = rest[..rest.find(']').unwrap()].split_whitespace().map(|v| v.parse().unwrap()).collect();
                ((n[2] - n[0]).round() as i64, (n[3] - n[1]).round() as i64)
            })
            .collect()
    }

    fn picture(w: u32, h: u32) -> Picture {
        Picture { pixels: RgbaImage::from_pixel(w, h, Rgba([200, 30, 30, 255])), density: None, layout: crate::print_layout::Layout::plain(crate::settings::PrintScaling::Shrink) }
    }

    /// One page an image, in their order, each sheet turned like its image: landscape A4 for a
    /// landscape photo, portrait for a portrait one; the page is the paper, not the image.
    #[test]
    fn one_page_an_image_turned_like_it() {
        let a4 = Sheet::with_margins(mm(210.0), mm(297.0), mm(6.35), mm(6.35), mm(14.224), mm(6.35));
        let mut pdf = Pdf::new();
        let wide = pdf.add(picture(800, 600), &a4).unwrap();
        let tall = pdf.add(picture(600, 800), &a4).unwrap();
        let small = pdf.add(picture(40, 30), &a4).unwrap();
        assert_eq!(pdf.pages(), 3);
        let bytes = pdf.finish().unwrap();
        assert!(bytes.starts_with(b"%PDF-"));
        assert_eq!(media_boxes(&bytes), [(842, 595), (595, 842), (842, 595)]);
        // Each image centred on its sheet when the margins let it.
        assert!((wide.1.image.x + wide.1.image.width / 2.0 - wide.0.width / 2.0).abs() < 1e-6);
        assert!((tall.1.image.x + tall.1.image.width / 2.0 - tall.0.width / 2.0).abs() < 1e-6);
        // 40 × 30 pixels at 96 dpi: 30 × 22.5 points, not enlarged.
        assert!((small.1.image.width - 30.0).abs() < 1e-6);
    }

    /// The image is a JPEG in the file (DCTDecode), not its pixels: 200 pages stay small.
    #[test]
    fn the_image_is_a_jpeg() {
        let a4 = Sheet::with_margins(mm(210.0), mm(297.0), mm(5.0), mm(5.0), mm(5.0), mm(5.0));
        let mut pdf = Pdf::new();
        pdf.add(picture(1200, 900), &a4).unwrap();
        let bytes = pdf.finish().unwrap();
        assert!(String::from_utf8_lossy(&bytes).contains("/DCTDecode"));
        assert!(bytes.len() < 200_000, "{} bytes", bytes.len());
    }

    /// A picture with no pixels makes no page.
    #[test]
    fn no_pixels_no_page() {
        let a4 = Sheet::with_margins(mm(210.0), mm(297.0), mm(5.0), mm(5.0), mm(5.0), mm(5.0));
        let mut pdf = Pdf::new();
        assert!(pdf.add(picture(0, 0), &a4).is_err());
        assert_eq!(pdf.pages(), 0);
    }

    /// `Fill`: the page's picture covers the printable area, cut before it is written: 800 × 200
    /// pixels on a landscape A4, 287 × 200 mm printable, keep 287 of them.
    #[test]
    fn fill_writes_what_goes_on_the_sheet() {
        let a4 = Sheet::with_margins(mm(210.0), mm(297.0), mm(5.0), mm(5.0), mm(5.0), mm(5.0));
        let mut pdf = Pdf::new();
        let layout = crate::print_layout::Layout::plain(crate::settings::PrintScaling::Fill);
        let (sheet, placed) = pdf.add(Picture { layout, ..picture(800, 200) }, &a4).unwrap();
        assert_eq!(placed.image, sheet.printable);
        let bytes = pdf.finish().unwrap();
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.contains("/Width 287") && text.contains("/Height 200"), "not cut");
    }
}
