//! What the filters, highlighters and cover boxes write into the pixels of the result, box by box:
//! turned by the box and by the document, cut by each edge of the image or out of it, upright,
//! within a thousandth of a degree of upright and oblique. The pixels and the boxes returned are
//! pinned as they were when the four functions had each their own copy of the turned box (audit
//! 5.16): a change in the geometry shows up here.

use image::{DynamicImage, Rgb, RgbImage, Rgba, RgbaImage};

use super::{cover, filter_in_place, highlight_in_place};
use crate::edit::doc::{Area, Pt};
use crate::edit::filter::Filter;

/// 40 × 30, every pixel different, the top left corner transparent (an empty corner of a turned
/// photo).
fn picture() -> RgbaImage {
    RgbaImage::from_fn(40, 30, |x, y| {
        let a = if x + y < 6 { 0 } else { 255 };
        Rgba([(x * 6) as u8, (y * 8) as u8, ((x * 7 + y * 13) % 256) as u8, a])
    })
}

/// The same in 16 bits, without alpha.
fn picture16() -> DynamicImage {
    DynamicImage::ImageRgb16(image::ImageBuffer::from_fn(40, 30, |x, y| Rgb([(x * 1500) as u16, (y * 2000) as u16, ((x * 7 + y * 13) * 97) as u16])))
}

/// The angles of the box and of the document: upright, a quarter turn made of both, within a
/// thousandth of a degree of upright on each side, oblique.
const TURNS: [(f32, f32); 6] = [(0.0, 0.0), (20.0, 70.0), (89.9995, 0.0), (0.0, 90.0004), (30.0, 7.5), (-20.0, 7.0)];

/// Where the box's centre lands in the result: inside, cut by the left, right, top and bottom
/// edges, out of the picture.
const CENTRES: [(f32, f32); 6] = [(18.37, 13.61), (1.23, 15.31), (38.64, 12.17), (21.13, 0.71), (17.29, 29.43), (80.11, 70.37)];

/// The corners of the crop in the turned photo.
const CORNERS: [(f32, f32); 2] = [(0.0, 0.0), (3.25, -2.5)];

/// Every case: the box (its centre in the document put where the result has it at `CENTRES`), the
/// document's angle, the corner.
fn cases() -> Vec<(Area, f32, (f32, f32))> {
    let mut all = Vec::new();
    for (rot, angle) in TURNS {
        for (rx, ry) in CENTRES {
            for (left, top) in CORNERS {
                let (s, c) = angle.to_radians().sin_cos();
                let (x, y) = (rx + left, ry + top);
                let centre = Pt::new(x * c + y * s, -x * s + y * c);
                all.push((Area { centre, w: 11.3, h: 7.7, rot }, angle, (left, top)));
            }
        }
    }
    all
}

/// FNV-1a of the bytes of the picture.
fn hash(img: &DynamicImage) -> u64 {
    img.as_bytes().iter().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ *b as u64).wrapping_mul(0x100_0000_01b3))
}

/// The box returned, in thousandths of a pixel.
fn milli(b: [f32; 4]) -> [i64; 4] {
    b.map(|v| (v * 1000.0).round() as i64)
}

/// One hash of all the pictures and boxes (a change in any of them changes it), and how many
/// cases changed some pixel (so a geometry that misses the picture altogether shows up too).
fn summary(results: &[(DynamicImage, Option<[f32; 4]>)], before: &DynamicImage) -> (u64, usize) {
    let mut h = 0xcbf2_9ce4_8422_2325_u64;
    for (img, b) in results {
        h = (h ^ hash(img)).wrapping_mul(0x100_0000_01b3);
        for v in b.map(milli).into_iter().flatten() {
            h = (h ^ v as u64).wrapping_mul(0x100_0000_01b3);
        }
    }
    (h, results.iter().filter(|(img, _)| img != before).count())
}

#[test]
fn filter_in_the_result_pinned() {
    let before = DynamicImage::ImageRgba8(picture());
    let got: Vec<_> = [(Filter::Pixelate, 3.0), (Filter::Gray, 0.0)]
        .into_iter()
        .map(|(filter, amount)| {
            let results: Vec<_> = cases()
                .into_iter()
                .map(|(area, angle, corner)| {
                    let mut img = before.clone();
                    let b = filter_in_place(&mut img, &area, angle, corner, filter, amount);
                    (img, Some(b))
                })
                .collect();
            summary(&results, &before)
        })
        .collect();
    assert_eq!(got, [(14530336668406309443, 60), (10149654495366100555, 60)], "Pixelate, Gray");
}

#[test]
fn highlighter_in_the_result_pinned() {
    let got: Vec<_> = [DynamicImage::ImageRgba8(picture()), picture16()]
        .into_iter()
        .map(|before| {
            let results: Vec<_> = cases()
                .into_iter()
                .map(|(area, angle, corner)| {
                    let mut img = before.clone();
                    highlight_in_place(&mut img, &area, angle, corner, [1.0, 0.9, 0.2]);
                    (img, None)
                })
                .collect();
            summary(&results, &before)
        })
        .collect();
    assert_eq!(got, [(16506173817320105503, 60), (18178114092336084425, 60)], "8 bits with alpha, 16 bits");
}

#[test]
fn cover_in_the_result_pinned() {
    let before = DynamicImage::ImageRgb8(RgbImage::from_fn(40, 30, |x, y| Rgb([(x * 6) as u8, (y * 8) as u8, 200])));
    let results: Vec<_> = cases()
        .into_iter()
        .map(|(area, angle, corner)| {
            let mut img = before.clone();
            let b = cover(&mut img, &area, angle, corner, [10, 20, 30]);
            (img, Some(b))
        })
        .collect();
    assert_eq!(summary(&results, &before), (10602226419027659985, 60));
}
