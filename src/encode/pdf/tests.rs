//! The PDFs read back from their bytes: every value in them is made up.

use std::io::Read;

use exif::{Field, In, Rational, Tag, Value};
use image::{GenericImageView, GrayImage, Rgb, RgbImage, Rgba, RgbaImage};

use super::*;
use crate::encode::density::{Density, Unit};
use crate::encode::tests::original_with;
use crate::meta_strip::Keep;
use crate::transform::{Op, Turn};

/// An object of a PDF: its dictionary and, for a stream, its bytes.
struct Object {
    dict: String,
    data: Vec<u8>,
}

/// The objects of a PDF written here, walked by the lengths they say.
fn objects(pdf: &[u8]) -> Vec<Object> {
    let find = |from: usize, what: &[u8]| crate::binary::find(&pdf[from..], what).map(|i| from + i);
    let (mut out, mut at) = (Vec::new(), 0);
    while let Some(start) = find(at, b" 0 obj") {
        let end = find(start, b"endobj").unwrap();
        let stream = find(start, b"\nstream\n").filter(|s| *s < end);
        let dict = String::from_utf8_lossy(&pdf[start + 6..stream.unwrap_or(end)]).into_owned();
        let data = stream.map_or(Vec::new(), |s| pdf[s + 8..s + 8 + number(&dict, "/Length") as usize].to_vec());
        at = stream.map_or(end, |s| s + 8 + data.len());
        out.push(Object { dict, data });
    }
    out
}

/// The number after `key`.
fn number(dict: &str, key: &str) -> i64 {
    let rest = dict.split_once(key).unwrap_or_else(|| panic!("no {key} in {dict}")).1;
    rest.trim_start().chars().take_while(char::is_ascii_digit).collect::<String>().parse().unwrap()
}

/// The numbers of the list after `key`.
fn list(dict: &str, key: &str) -> Vec<f64> {
    let rest = dict.split_once(key).unwrap().1;
    rest.split_once('[').unwrap().1.split_once(']').unwrap().0.split_whitespace().map(|n| n.parse().unwrap()).collect()
}

/// The pictures of a PDF, their transparency left out.
fn pictures(pdf: &[u8]) -> Vec<Object> {
    let mut all = objects(pdf);
    let masks: Vec<String> = all.iter().filter_map(|o| o.dict.split_once("/SMask ")).map(|(_, r)| r.split(' ').next().unwrap().to_string()).collect();
    assert!(masks.len() <= 1, "one picture with a mask at most in these tests");
    all.retain(|o| o.dict.contains("/Subtype/Image"));
    if !masks.is_empty() {
        // The mask is written before its picture.
        all.remove(0);
    }
    all
}

fn picture(pdf: &[u8]) -> Object {
    pictures(pdf).remove(0)
}

fn mask(pdf: &[u8]) -> Object {
    assert!(picture(pdf).dict.contains("/SMask"));
    objects(pdf).into_iter().find(|o| o.dict.contains("/Subtype/Image")).unwrap()
}

/// The size of the page and the matrix that places the picture on it.
fn laid(pdf: &[u8]) -> (Vec<f64>, Vec<f64>) {
    let all = objects(pdf);
    let page = all.iter().find(|o| o.dict.contains("/MediaBox")).unwrap();
    let content = all.iter().find(|o| o.data.ends_with(b"Q")).unwrap();
    let text = String::from_utf8(content.data.clone()).unwrap();
    let matrix = text.split(" cm").next().unwrap().split_whitespace().filter_map(|n| n.trim_start_matches('q').parse().ok()).collect();
    (list(&page.dict, "/MediaBox")[2..].to_vec(), matrix)
}

fn inflated(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    flate2::read::ZlibDecoder::new(data).read_to_end(&mut out).unwrap();
    out
}

/// The pixels of a picture or mask compressed as a PNG: read by the PNG decoder of `image`, given
/// the header the dictionary describes.
fn unpacked(o: &Object) -> DynamicImage {
    assert!(o.dict.contains("/FlateDecode") && number(&o.dict, "/Predictor") == 15, "{}", o.dict);
    let (w, h, bits) = (number(&o.dict, "/Width"), number(&o.dict, "/Height"), number(&o.dict, "/BitsPerComponent"));
    let colors = number(&o.dict, "/Colors");
    assert_eq!(number(&o.dict, "/Columns"), w);
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    let head = [&(w as u32).to_be_bytes()[..], &(h as u32).to_be_bytes(), &[bits as u8, if colors == 1 { 0 } else { 2 }, 0, 0, 0]].concat();
    crate::meta_write::chunk(&mut png, b"IHDR", &head);
    crate::meta_write::chunk(&mut png, b"IDAT", &o.data);
    crate::meta_write::chunk(&mut png, b"IEND", &[]);
    image::load_from_memory(&png).unwrap()
}

fn options() -> Options {
    Options { format: Format::Pdf, ..Options::default() }
}

fn lossless() -> Options {
    Options { pdf_lossless: true, ..options() }
}

/// A picture in colour, no pixel pure black or white.
fn colours(w: u32, h: u32) -> DynamicImage {
    DynamicImage::ImageRgb8(RgbImage::from_fn(w, h, |x, y| Rgb([(x * 5 % 200) as u8 + 20, (y * 7 % 200) as u8 + 20, 90])))
}

fn plain(image: DynamicImage) -> Original {
    original_with(image, None, None, None, None)
}

fn dpi(d: u32) -> Density {
    Density::new(Unit::Inch, (d, 1), (d, 1)).unwrap()
}

/// Bytes that name the colour space of a profile, no real one.
fn profile(space: &[u8; 4]) -> Vec<u8> {
    [&b"no real profile."[..], space, b" made up for the tests"].concat()
}

#[track_caller]
fn close(a: &[f64], b: &[f64]) {
    assert!(a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.01), "{a:?}, wanted {b:?}");
}

/// A JPEG of 3 × 2 pixels drawn by the matrix of `pdf` is `seen`: each of its pixels in its place.
#[cfg(feature = "pdf")]
#[track_caller]
fn drawn_as(pdf: &[u8], stored: &DynamicImage, seen: &DynamicImage) {
    let (page, m) = laid(pdf);
    let (w, h) = (f64::from(stored.width()), f64::from(stored.height()));
    for (x, y, pixel) in stored.pixels() {
        // A picture is a square of side 1, its first line on top.
        let (u, v) = ((f64::from(x) + 0.5) / w, 1.0 - (f64::from(y) + 0.5) / h);
        let (px, py) = (m[0] * u + m[2] * v + m[4], m[1] * u + m[3] * v + m[5]);
        let at = (px / page[0] * f64::from(seen.width()), (1.0 - py / page[1]) * f64::from(seen.height()));
        assert_eq!(seen.get_pixel(at.0 as u32, at.1 as u32), pixel, "{x}, {y} at {at:?} with {m:?}");
    }
}

/// A photo in the PDF of the OCR, in each of the eight orientations of the EXIF: its JPEG byte for
/// byte, and the page as it is seen, turned in the viewer too.
#[cfg(feature = "pdf")]
#[test]
fn a_jpeg_as_it_is() {
    let stored = colours(3, 2);
    for orientation in 1..=8 {
        let exif = Turn::from_orientation(image::metadata::Orientation::from_exif(orientation).unwrap());
        let file = crate::ocr_engine::tests::jpeg(&stored, Some(orientation.into()));
        for viewer in [Turn::default(), Turn::default().then(Op::Cw), Turn::default().then(Op::FlipH)] {
            let mut upright = stored.clone();
            exif.apply(&mut upright);
            let original = Original::with_meta(upright, &file);
            let seen = viewer.turned(&original.image).unwrap_or_else(|| original.image.clone());
            let mut doc = Document::new();
            doc.add(original.scan_page(&seen, Some(&file), viewer, 300).unwrap()).unwrap();
            let pdf = doc.finish().unwrap();
            let p = picture(&pdf);
            assert!(p.data == file && p.dict.contains("/DCTDecode"), "orientation {orientation}");
            assert_eq!((number(&p.dict, "/Width"), number(&p.dict, "/Height")), (3, 2));
            // Pages smaller than 3 points are not made: one of 3 × 2 pixels at 24 dpi.
            let mut doc = Document::new();
            doc.add(original.scan_page(&seen, Some(&file), viewer, 24).unwrap()).unwrap();
            drawn_as(&doc.finish().unwrap(), &stored, &seen);
        }
    }
}

/// What does not go as it is keeps its pixels without loss: a JPEG cut short, CMYK, of another size
/// than its picture, a PNG. The page is as large as the picture at the resolution given.
#[cfg(feature = "pdf")]
#[test]
fn a_scan_without_loss() {
    let image = colours(60, 40);
    let jpeg = crate::ocr_engine::tests::jpeg(&image, None);
    let sof = jpeg.windows(2).position(|w| w == [0xFF, 0xC0]).unwrap();
    let cmyk = [&jpeg[..sof + 9], &[4], &jpeg[sof + 10..]].concat();
    let larger = crate::ocr_engine::tests::jpeg(&colours(61, 40), None);
    for (what, file) in [("cut", &jpeg[..jpeg.len() - 2]), ("cmyk", &cmyk), ("another size", &larger), ("a png", b"\x89PNG made up")] {
        let mut doc = Document::new();
        doc.add(plain(image.clone()).scan_page(&image, Some(file), Turn::default(), 200).unwrap()).unwrap();
        let pdf = doc.finish().unwrap();
        assert_eq!(unpacked(&picture(&pdf)), image, "{what}");
        close(&laid(&pdf).0, &[21.6, 14.4]);
    }
}

/// The resolution of a scanner is the page's; that of a screen, of a phone, or none is not.
#[cfg(feature = "pdf")]
#[test]
fn the_resolution_of_a_scan() {
    for (density, want) in [(None, 300), (Some(dpi(72)), 300), (Some(dpi(149)), 300), (Some(dpi(150)), 150), (Some(dpi(600)), 600), (Some(dpi(2400)), 300)] {
        let scan = Original { density, ..plain(colours(4, 4)) };
        assert_eq!((scan.scan_dpi(), scan.said_dpi()), (want, density.and(Some(want)).filter(|_| [150, 600].contains(&want))));
    }
}

/// The sheet turned as the picture, the picture in the margins of 1 cm and centred.
#[test]
fn pages_of_every_paper() {
    let m = mm(10.0);
    for (paper, w, h) in [(Paper::A4, 595.276, 841.89), (Paper::A3, 841.89, 1190.551), (Paper::Letter, 612.0, 792.0)] {
        let o = Options { pdf_paper: paper, ..options() };
        // Tall, wide, square: all larger than the sheet at 96 dpi.
        let (page, at) = laid(&plain(colours(1500, 3000)).encode(&o).unwrap());
        close(&page, &[w, h]);
        let tall = (h - 2.0 * m).min((w - 2.0 * m) * 2.0);
        close(&at, &[tall / 2.0, 0.0, 0.0, tall, (w - tall / 2.0) / 2.0, (h - tall) / 2.0]);
        let (page, at) = laid(&plain(colours(3000, 1500)).encode(&o).unwrap());
        close(&page, &[h, w]);
        close(&at, &[tall, 0.0, 0.0, tall / 2.0, (h - tall) / 2.0, (w - tall / 2.0) / 2.0]);
        let (page, at) = laid(&plain(colours(2000, 2000)).encode(&o).unwrap());
        close(&page, &[w, h]);
        let side = w - 2.0 * m;
        close(&at, &[side, 0.0, 0.0, side, m, (h - side) / 2.0]);
        // 96 × 48 pixels at 96 dpi: an inch by half an inch, not enlarged.
        close(&laid(&plain(colours(96, 48)).encode(&o).unwrap()).1[..4], &[72.0, 0.0, 0.0, 36.0]);
    }
}

/// "As large as the image": no margins, at the density of the file between 96 and 300 dpi; no
/// side longer nor shorter than the readers take.
#[test]
fn pages_as_large_as_the_picture() {
    let o = Options { pdf_paper: Paper::Image, ..options() };
    let of = |density, w, h| laid(&Original { density, ..plain(colours(w, h)) }.encode(&o).unwrap());
    for (density, side) in [(None, 72.0), (Some(dpi(72)), 72.0), (Some(dpi(192)), 36.0), (Some(dpi(1200)), 23.04)] {
        let (page, at) = of(density, 96, 192);
        close(&page, &[side, side * 2.0]);
        close(&at, &[side, 0.0, 0.0, side * 2.0, 0.0, 0.0]);
    }
    let (page, at) = of(None, 40_000, 100);
    close(&page, &[14_400.0, 36.0]);
    close(&at, &[14_400.0, 0.0, 0.0, 36.0, 0.0, 0.0]);
    let (page, at) = of(None, 1, 96);
    close(&page, &[3.0, 72.0]);
    close(&at, &[0.75, 0.0, 0.0, 72.0, 1.125, 0.0]);
}

/// The page does not depend on the metadata kept, nor on the compression.
#[test]
fn the_same_page_without_metadata() {
    for density in [dpi(300), Density::new(Unit::Cm, (100, 1), (50, 1)).unwrap()] {
        let original = Original { density: Some(density), ..plain(colours(300, 200)) };
        for paper in Paper::ALL {
            let of = |meta, pdf_lossless| laid(&original.encode(&Options { pdf_paper: paper, meta, pdf_lossless, ..options() }).unwrap());
            let all = of(Keep::All, false);
            assert!(paper != Paper::A4 || all.1[0] < 100.0, "at its density: {all:?}");
            for keep in Keep::ALL {
                assert_eq!((of(keep, false), of(keep, true)), (all.clone(), all.clone()), "{paper:?} {keep:?}");
            }
        }
    }
}

/// With a quality: a baseline JPEG, whatever was left ticked for a JPEG file, whose pixels are
/// those of the picture; turned with the picture.
#[test]
fn a_plain_jpeg() {
    let ticked = Options { jpeg_lossless: true, arithmetic: true, progressive: true, optimize: false, jpeg_quality: 95, chroma: Chroma::Full, ..options() };
    let original = plain(colours(60, 40));
    let p = picture(&original.encode(&ticked).unwrap());
    assert!(p.dict.contains("/DCTDecode") && p.dict.contains("/DeviceRGB") && number(&p.dict, "/BitsPerComponent") == 8, "{}", p.dict);
    let kinds: Vec<u8> = crate::jpeg_segments::segments(&p.data).iter().map(|s| s.0).collect();
    assert!(kinds.contains(&0xC0) && !kinds.iter().any(|k| matches!(k, 0xC1..=0xC3 | 0xC5..=0xCB | 0xCC..=0xCF)), "{kinds:x?}");
    let near = |a: &DynamicImage, b: &DynamicImage| a.dimensions() == b.dimensions() && a.to_rgb8().iter().zip(b.to_rgb8().iter()).all(|(a, b)| a.abs_diff(*b) < 16);
    assert!(near(&image::load_from_memory(&p.data).unwrap(), &original.image));
    assert_eq!(original.pdf_picture(&ticked).unwrap(), p.data, "the preview is the picture of the page");
    let cw = Options { turn: Turn::default().then(Op::Cw), ..ticked };
    let turned = picture(&original.encode(&cw).unwrap());
    assert_eq!((number(&turned.dict, "/Width"), number(&turned.dict, "/Height")), (40, 60));
    assert!(near(&image::load_from_memory(&turned.data).unwrap(), &original.image.rotate90()));
    // Half resolution of the colours, when asked.
    let quarter = picture(&original.encode(&options()).unwrap());
    assert_eq!(crate::encode::jpeg_quality::of(&quarter.data), Some((90, Chroma::Quarter)));
}

/// Without loss: the same pixels, in 8 and 16 bits, in colour and in greys, the transparency in a
/// mask, none for one opaque everywhere.
#[test]
fn the_same_pixels_without_loss() {
    use DynamicImage::*;
    // Two different bytes in each sample, so that their order shows.
    let deep = |x: u32, y: u32, c: u32| (0x0102 + x * 0x0307 + y * 0x0509 + c * 0x0B01) as u16;
    let pictures = [
        (colours(33, 21), "DeviceRGB", 8),
        (ImageLuma8(GrayImage::from_fn(33, 21, |x, y| Luma([(x * 3 + y) as u8 + 9]))), "DeviceGray", 8),
        (ImageRgb16(ImageBuffer::from_fn(33, 21, |x, y| Rgb([deep(x, y, 0), deep(x, y, 1), deep(x, y, 2)]))), "DeviceRGB", 16),
        (ImageLuma16(ImageBuffer::from_fn(33, 21, |x, y| Luma([deep(x, y, 0)]))), "DeviceGray", 16),
    ];
    for (image, space, bits) in pictures {
        let p = picture(&plain(image.clone()).encode(&lossless()).unwrap());
        assert!(p.dict.contains(space) && !p.dict.contains("/SMask") && number(&p.dict, "/BitsPerComponent") == bits, "{}", p.dict);
        assert_eq!(unpacked(&p), image, "{space} {bits}");
    }
    let clear = |a: fn(u32, u32) -> u8| RgbaImage::from_fn(33, 21, |x, y| Rgba([(x * 7) as u8, (y * 9) as u8, 30, a(x, y)]));
    let some = ImageRgba8(clear(|x, y| (x * y) as u8));
    let pdf = plain(some.clone()).encode(&lossless()).unwrap();
    assert_eq!(unpacked(&picture(&pdf)), ImageRgb8(some.to_rgb8()));
    assert_eq!(unpacked(&mask(&pdf)), ImageLuma8(GrayImage::from_fn(33, 21, |x, y| Luma([(x * y) as u8]))));
    assert!(!picture(&plain(ImageRgba8(clear(|_, _| 255))).encode(&lossless()).unwrap()).dict.contains("/SMask"));
    let deep_alpha = ImageRgba16(ImageBuffer::from_fn(33, 21, |x, y| Rgba([deep(x, y, 0), deep(x, y, 1), deep(x, y, 2), deep(x, y, 3)])));
    let pdf = plain(deep_alpha.clone()).encode(&lossless()).unwrap();
    assert_eq!(unpacked(&picture(&pdf)), ImageRgb16(deep_alpha.to_rgb16()));
    assert_eq!(unpacked(&mask(&pdf)), ImageLuma16(ImageBuffer::from_fn(33, 21, |x, y| Luma([deep(x, y, 3)]))));
    // With a quality, transparent parts on white.
    let p = picture(&plain(ImageRgba8(RgbaImage::from_pixel(16, 16, Rgba([10, 20, 30, 0])))).encode(&options()).unwrap());
    assert!(!p.dict.contains("/SMask"));
    assert_eq!(image::load_from_memory(&p.data).unwrap().to_rgb8().get_pixel(8, 8), &Rgb([255, 255, 255]));
}

/// Greys in one channel in the JPEG too, with their own profile and never one of the other kind.
#[test]
fn greys_and_their_profile() {
    let grey = DynamicImage::ImageLuma8(GrayImage::from_fn(20, 10, |x, y| Luma([(x * 5 + y) as u8 + 30])));
    for (image, space, chroma, kept, channels) in [
        (&grey, b"GRAY", Chroma::Quarter, true, 1),
        (&grey, b"RGB ", Chroma::Quarter, false, 1),
        (&colours(20, 10), b"RGB ", Chroma::Quarter, true, 3),
        (&colours(20, 10), b"RGB ", Chroma::Grey, false, 1),
        (&colours(20, 10), b"CMYK", Chroma::Quarter, false, 3),
    ] {
        for (pdf_lossless, meta) in [(false, Keep::All), (false, Keep::Nothing), (true, Keep::All), (true, Keep::Nothing)] {
            // The greys asked of a JPEG are not of a page without loss.
            let (kept, channels) = if pdf_lossless && chroma == Chroma::Grey { (true, 3) } else { (kept, channels) };
            let original = original_with(image.clone(), None, Some(profile(space)), None, None);
            let pdf = original.encode(&Options { pdf_lossless, chroma, meta, ..options() }).unwrap();
            let p = picture(&pdf);
            assert_eq!(p.dict.contains("/ICCBased"), kept, "{space:?} {pdf_lossless}: {}", p.dict);
            let icc = objects(&pdf).into_iter().find(|o| o.data == profile(space));
            assert_eq!(icc.is_some(), kept);
            match icc {
                Some(icc) => assert_eq!(number(&icc.dict, "/N "), channels),
                None => assert!(p.dict.contains(if channels == 1 { "/DeviceGray" } else { "/DeviceRGB" }), "{}", p.dict),
            }
            if !pdf_lossless {
                assert_eq!(image::load_from_memory(&p.data).unwrap().color().channel_count(), channels as u8);
            }
        }
    }
}

/// Only black and only white, whatever holds them: one bit a pixel and the same pixels, though a
/// JPEG is chosen; not with a single grey, nor with a transparent pixel.
#[test]
fn black_and_white_in_bits() {
    use DynamicImage::*;
    let white = |x: u32, y: u32| (x * 7 + y * 3) % 5 < 2;
    // Not a multiple of 8: the last byte of a line is not full.
    let page = GrayImage::from_fn(29, 11, |x, y| Luma([if white(x, y) { 255 } else { 0 }]));
    let grey = ImageLuma8(page.clone());
    for image in [grey.clone(), ImageRgb8(grey.to_rgb8()), ImageRgba8(grey.to_rgba8()), ImageLuma16(grey.to_luma16()), ImageRgba16(grey.to_rgba16())] {
        for o in [options(), lossless()] {
            let p = picture(&plain(image.clone()).encode(&o).unwrap());
            assert!(number(&p.dict, "/BitsPerComponent") == 1 && p.dict.contains("/DeviceGray") && !p.dict.contains("/Predictor"), "{}", p.dict);
            let bits = inflated(&p.data);
            assert_eq!(bits.len(), 4 * 11);
            assert!((0..11).all(|y| (0..29).all(|x| (bits[y as usize * 4 + x as usize / 8] >> (7 - x % 8) & 1 == 1) == white(x, y))));
            let shown = image::load_from_memory(&plain(image.clone()).pdf_picture(&o).unwrap()).unwrap();
            assert_eq!(shown.to_luma8(), page, "the preview without loss too");
        }
    }
    let mut one_grey = page.clone();
    one_grey.put_pixel(28, 10, Luma([254]));
    let mut clear = grey.to_rgba8();
    clear.get_pixel_mut(0, 0)[3] = 254;
    for image in [ImageLuma8(one_grey), ImageRgba8(clear), ImageRgb32F(grey.to_rgb32f())] {
        assert_eq!(number(&picture(&plain(image).encode(&options()).unwrap()).dict, "/BitsPerComponent"), 8);
    }
}

/// A position in the EXIF and in the XMP, a city in the XMP and in the IPTC: made up, in the open
/// sea, with an author that stays.
fn with_a_place(image: DynamicImage) -> Original {
    let f = |tag, value| Field { tag, ifd_num: In::PRIMARY, value };
    let degrees = |n: u32| Value::Rational(vec![Rational::from((n, 1_000_003)), (0, 1).into(), (0, 1).into()]);
    let exif = crate::meta::write_exif(
        &[
            f(Tag::Make, Value::Ascii(vec![b"MadeUpMaker".to_vec()])),
            f(Tag::DateTimeOriginal, Value::Ascii(vec![b"2001:02:03 04:05:06".to_vec()])),
            f(Tag::GPSLatitudeRef, Value::Ascii(vec![b"N".to_vec()])),
            f(Tag::GPSLatitude, degrees(LATITUDE)),
            f(Tag::GPSLongitudeRef, Value::Ascii(vec![b"W".to_vec()])),
            f(Tag::GPSLongitude, degrees(LONGITUDE)),
            f(Tag::GPSAreaInformation, Value::Undefined(b"ASCII\0\0\0MadeUpArea".to_vec(), 0)),
        ],
        true,
    );
    let xmp = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
<rdf:Description rdf:about="" xmlns:exif="http://ns.adobe.com/exif/1.0/" xmlns:photoshop="http://ns.adobe.com/photoshop/1.0/" xmlns:dc="http://purl.org/dc/elements/1.1/" exif:GPSLatitude="30,12.3456N" photoshop:City="MadeUpTown">
<dc:creator><rdf:Seq><rdf:li>MadeUpAuthor</rdf:li></rdf:Seq></dc:creator></rdf:Description></rdf:RDF></x:xmpmeta>"#;
    let irb = crate::meta_write::irb_of_iim(&crate::xmp::tests::iim(&[(105, "MadeUpHeadline"), (90, "MadeUpCity"), (101, "MadeUpCountry")]));
    original_with(image, exif, None, Some(xmp.as_bytes().to_vec()), Some(irb))
}

const LATITUDE: u32 = 30_205_851;
const LONGITUDE: u32 = 41_207_863;

/// Every byte of `pdf` where something can be read: as it is, and what its streams hold once
/// decompressed.
fn readable(pdf: &[u8]) -> Vec<Vec<u8>> {
    let packed = objects(pdf).into_iter().filter(|o| o.dict.contains("/FlateDecode")).map(|o| inflated(&o.data));
    std::iter::once(pdf.to_vec()).chain(packed).collect()
}

/// Any trace of the place of `with_a_place`, by name.
fn traces(pdf: &[u8]) -> Vec<String> {
    let mut wanted: Vec<(String, Vec<u8>)> = ["MadeUpTown", "MadeUpCity", "MadeUpCountry", "MadeUpArea", "GPS", "30,12.3456", "41,12.464"].iter().map(|t| (t.to_string(), t.as_bytes().to_vec())).collect();
    for (what, n) in [("latitude", LATITUDE), ("longitude", LONGITUDE)] {
        wanted.push((format!("{what}, little endian"), n.to_le_bytes().to_vec()));
        wanted.push((format!("{what}, big endian"), n.to_be_bytes().to_vec()));
    }
    let all = readable(pdf);
    wanted.into_iter().filter(|(_, w)| all.iter().any(|b| crate::binary::find(b, w).is_some())).map(|(what, _)| what).collect()
}

/// #55 in a PDF: everything kept, all but the place, nothing but the profile; looked for in every
/// byte of the file and of its decompressed streams.
#[test]
fn metadata_as_asked() {
    let bits = DynamicImage::ImageLuma8(GrayImage::from_fn(16, 16, |x, _| Luma([if x < 8 { 0 } else { 255 }])));
    for (image, pdf_lossless) in [(colours(32, 16), false), (colours(32, 16), true), (bits, false)] {
        let jpeg = image.color().has_color() && !pdf_lossless;
        let original = with_a_place(image);
        assert!(original.has_place(Format::Pdf));
        let made = |meta| original.encode(&Options { pdf_lossless, meta, ..options() }).unwrap();
        let has = |pdf: &[u8], text: &str| readable(pdf).iter().any(|b| crate::binary::find(b, text.as_bytes()).is_some());
        let all = made(Keep::All);
        for text in ["MadeUpTown", "MadeUpCity", "30,12.3456N", "MadeUpAuthor", "MadeUpHeadline"] {
            // The IPTC joins the XMP where there is no JPEG to hold it: a city it already has stays.
            assert!(has(&all, text) || (!jpeg && text == "MadeUpCity"), "{text}");
        }
        if jpeg {
            let back = Original::with_meta(original.image.clone(), &picture(&all).data);
            assert_eq!((back.exif, back.irb), (original.exif.clone(), original.irb.clone()), "the JPEG as a JPEG file");
        }
        // The XMP is that of the picture and, for a single page, of the document.
        let of = |pdf: &[u8], mark: &str| objects(pdf).iter().filter(|o| o.dict.contains(mark) && o.dict.contains("/Metadata")).count();
        assert_eq!((of(&all, "/Subtype/Image"), of(&all, "/Catalog")), (1, 1));
        let shared = made(Keep::NoPlace);
        assert_eq!(traces(&shared), Vec::<String>::new());
        for text in ["MadeUpAuthor", "MadeUpHeadline", "MadeUpMaker", if jpeg { "2001:02:03" } else { "2001-02-03T04:05:06" }] {
            assert!(has(&all, text) && has(&shared, text), "{text}");
        }
        let bare = made(Keep::Nothing);
        assert_eq!(traces(&bare), Vec::<String>::new());
        assert!(!has(&bare, "MadeUp") && !has(&bare, "2001") && !has(&bare, "/Metadata"));
        assert!(traces(&all).len() > 3, "the search finds a place that is there: {:?}", traces(&all));
    }
}

/// A position that only the EXIF has, said again in the XMP of a page without loss: there with
/// everything kept, no trace of it otherwise.
#[test]
fn the_position_of_the_exif() {
    let original = Original { xmp: None, irb: None, ..with_a_place(colours(32, 16)) };
    let made = |meta| original.encode(&Options { meta, ..lossless() }).unwrap();
    let xmp = |pdf: &[u8]| objects(pdf).into_iter().find(|o| o.dict.contains("/Subtype/XML")).map(|o| crate::xmp_fields::read(&o.data));
    let (lat, lon) = xmp(&made(Keep::All)).unwrap().gps.unwrap();
    let of = |n: u32| f64::from(n) / 1_000_003.0;
    assert!((lat - of(LATITUDE)).abs() < 1e-9 && (lon + of(LONGITUDE)).abs() < 1e-9, "{lat} {lon}");
    assert!(["GPS", "30,12.3456", "41,12.464"].iter().all(|t| traces(&made(Keep::All)).contains(&t.to_string())));
    let shared = made(Keep::NoPlace);
    assert_eq!((traces(&shared), xmp(&shared).unwrap().taken.as_deref()), (Vec::new(), Some("2001-02-03T04:05:06")));
    assert_eq!((traces(&made(Keep::Nothing)), xmp(&made(Keep::Nothing)).is_none()), (Vec::new(), true));
}

/// The XMP of a page, which for a page alone is the document's, does not say it is a JPEG or a PNG
/// file: with a quality, without loss and in black and white, written as an attribute or as an
/// element; the rest of it stays.
#[test]
fn no_kind_of_file_in_the_xmp() {
    let bits = DynamicImage::ImageLuma8(GrayImage::from_fn(16, 16, |x, _| Luma([if x < 8 { 0 } else { 255 }])));
    for (image, o) in [(colours(32, 16), options()), (colours(32, 16), lossless()), (bits, options())] {
        for (attribute, element) in [(" dc:format=\"image/jpeg\"", ""), ("", "<dc:format>image/png</dc:format>")] {
            let xmp = format!(
                r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:dc="http://purl.org/dc/elements/1.1/"{attribute}>{element}<dc:creator><rdf:Seq><rdf:li>MadeUpAuthor</rdf:li></rdf:Seq></dc:creator></rdf:Description></rdf:RDF></x:xmpmeta>"#
            );
            let original = Original { xmp: Some(xmp.into_bytes()), irb: None, ..with_a_place(image.clone()) };
            for meta in [Keep::All, Keep::NoPlace] {
                let pdf = original.encode(&Options { meta, ..o }).unwrap();
                let said = objects(&pdf).into_iter().find(|o| o.dict.contains("/Subtype/XML")).unwrap().data;
                let said = String::from_utf8(said).unwrap();
                assert!(!said.contains("dc:format") && !said.contains("image/") && said.contains("MadeUpAuthor"), "{said}");
            }
        }
    }
}

/// What a page says it leaves out: as a JPEG file with a quality, but not the XMP, whole beside
/// the JPEG; nothing without loss.
#[test]
fn left_out_as_a_jpeg() {
    let big = |n: usize| crate::meta_write::irb_of_iim(&crate::xmp::tests::iim(&vec![(25, "a made up keyword of some length"); n]));
    let original = original_with(colours(16, 16), None, None, None, Some(big(3000)));
    assert!(original.left_out(&options()).iptc && original.left_out(&Options { format: Format::Jpeg, ..options() }).iptc);
    assert!(!original.left_out(&lossless()).any() && !original.left_out(&Options { meta: Keep::Nothing, ..options() }).any());
}

/// Several pages in their order, each with its own sheet and its own XMP, none of the document.
#[test]
fn several_pages() {
    let mut d = Document::new();
    assert!(Document::new().finish().is_err(), "no pages");
    for (w, h) in [(40, 20), (20, 40), (30, 30)] {
        let before = d.len();
        let page = with_a_place(colours(w, h)).pdf_page(&options()).unwrap();
        let weight = page.len();
        d.add(page).unwrap();
        assert!(d.len() >= before + weight && d.len() < before + weight + 1500);
    }
    assert_eq!(d.pages(), 3);
    let pdf = d.finish().unwrap();
    assert_eq!(pictures(&pdf).iter().map(|p| number(&p.dict, "/Width")).collect::<Vec<_>>(), [40, 20, 30]);
    let all = objects(&pdf);
    let tree = all.iter().find(|o| o.dict.contains("/Kids")).unwrap();
    assert_eq!(number(&tree.dict, "/Count"), 3);
    assert!(pictures(&pdf).iter().all(|p| p.dict.contains("/Metadata")));
    assert!(!all.iter().any(|o| o.dict.contains("/Catalog") && o.dict.contains("/Metadata")));
    let wide: Vec<bool> = all.iter().filter(|o| o.dict.contains("/MediaBox")).map(|o| list(&o.dict, "/MediaBox")).map(|b| b[2] > b[3]).collect();
    assert_eq!(wide, [true, false, false]);
}

/// Past the limit of the file, and a side longer than the 65500 pixels of a JPEG: an error the user
/// can read, and a document still good.
#[test]
fn too_large_is_an_error() {
    let page = || plain(colours(200, 200)).pdf_page(&options()).unwrap();
    // The limit of every document; what is past one is tried below with a small one.
    assert_eq!(Document::new().room(), Document::within(LIMIT).room());
    // Refused, a page leaves the document as it was.
    let mut d = Document::within(3 * page().len() / 2);
    assert_eq!(d.add(Page { mask: Some(vec![0; page().len()]), ..page() }), Err(PAST_LIMIT.to_string()));
    assert_eq!(d.pages(), 0);
    d.add(page()).unwrap();
    assert_eq!(d.pages(), 1);
    // The second page has no room; then a page that has it, but not the end of the file.
    let of = |limit| {
        let mut d = Document::within(limit);
        let added = [d.add(page()), d.add(page())].map(|r| r.is_ok());
        (added, d.len(), d.finish().map(|pdf| pdf.len()))
    };
    let (_, both, Ok(whole)) = of(LIMIT) else { panic!("within 1 GB") };
    assert_eq!(of(whole), ([true, true], both, Ok(whole)));
    assert_eq!(of(whole - 1), ([true, true], both, Err(PAST_LIMIT.to_string())));
    let ([true, false], one, Ok(_)) = of(both - page().len()) else { panic!("the second page has no room") };
    assert!(one < both);
    let long = plain(colours(JPEG_SIDE + 1, 1));
    assert_eq!(long.encode(&options()), Err(TOO_LARGE.to_string()));
    assert_eq!(number(&picture(&long.encode(&lossless()).unwrap()).dict, "/Width"), i64::from(JPEG_SIDE) + 1);
    let it = crate::i18n::I18n::new("it");
    assert!(it.told_plainly("convert-error", TOO_LARGE, "convert-error-other").contains("PDF"), "said, not only refused");
}

/// A colour of Display P3, whose channels are as those of sRGB, in sRGB (the primaries of the two,
/// SMPTE EG 432-1 and IEC 61966-2-1, both with the white D65).
fn p3_to_srgb(p3: [u8; 3]) -> [u8; 3] {
    let [r, g, b] = p3.map(|v| {
        let v = f64::from(v) / 255.0;
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    });
    [1.224940 * r - 0.224940 * g, -0.042057 * r + 1.042057 * g, -0.019638 * r - 0.078636 * g + 1.098274 * b].map(|v| {
        let v = v.clamp(0.0, 1.0);
        let v = if v <= 0.0031308 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 };
        (v * 255.0).round() as u8
    })
}

/// The PDFs as poppler reads them: sound, their pages measured, the pictures as they were put and
/// drawn with their colours.
#[test]
#[ignore = "needs poppler (pdfinfo, pdfimages, pdftoppm) and exiftool"]
fn pdf_read_by_poppler_live() {
    use DynamicImage::*;
    let dir = std::env::temp_dir().join(format!("ecs-pdf-poppler-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let run = |tool: &str, args: &[&str]| {
        let out = std::process::Command::new(tool).args(args).current_dir(&dir).output().unwrap_or_else(|e| panic!("{tool}: {e}"));
        let said = String::from_utf8_lossy(&out.stderr).into_owned();
        assert!(out.status.success() && said.is_empty(), "{tool} {args:?}: {said}");
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    // Four flat quarters, so that neither the JPEG nor the drawing blurs their middle.
    let quarters = RgbImage::from_fn(192, 96, |x, y| Rgb([if x < 96 { 220 } else { 30 }, if y < 48 { 200 } else { 60 }, 90]));
    let colour = ImageRgb8(quarters);
    let bits = ImageLuma8(GrayImage::from_fn(192, 96, |x, y| Luma([if (x < 96) == (y < 48) { 0 } else { 255 }])));
    let clear = ImageRgba8(RgbaImage::from_fn(192, 96, |x, _| Rgba([200, 40, 90, if x < 96 { 255 } else { 0 }])));
    let cases = [
        ("jpeg", &colour, options(), "jpeg", "rgb", 8),
        ("lossless", &colour, lossless(), "image", "rgb", 8),
        ("deep", &ImageRgb16(colour.to_rgb16()), lossless(), "image", "rgb", 16),
        ("grey", &ImageLuma8(colour.to_luma8()), options(), "jpeg", "gray", 8),
        ("bits", &bits, options(), "image", "gray", 1),
        ("clear", &clear, lossless(), "image", "rgb", 8),
    ];
    for (name, image, o, encoding, space, depth) in cases {
        for (paper, size) in [(Paper::A4, "841.89 x 595.276 pts (A4)"), (Paper::Image, "144 x 72 pts")] {
            let original = with_a_place(image.clone());
            std::fs::write(dir.join("a.pdf"), original.encode(&Options { pdf_paper: paper, jpeg_quality: 95, ..o }).unwrap()).unwrap();
            let info = run("pdfinfo", &["a.pdf"]);
            assert!(info.contains(size) && info.lines().any(|l| l.starts_with("Pages:") && l.ends_with(" 1")), "{name}: {info}");
            let line = run("pdfimages", &["-list", "a.pdf"]).lines().nth(2).unwrap().to_string();
            let cells: Vec<&str> = line.split_whitespace().collect();
            assert_eq!((cells[3], cells[4], cells[7]), ("192", "96", &*depth.to_string()), "{name}: {line}");
            assert!(cells[5].contains(space) || cells[5] == "icc", "{name}: {line}");
            assert_eq!(cells[8], encoding, "{name}: {line}");
            // At 96 dpi a pixel of the page is one of the picture.
            run("pdftoppm", &["-r", "96", "-png", "-singlefile", "a.pdf", "a"]);
            let drawn = image::open(dir.join("a.png")).unwrap().to_rgb8();
            let (left, top) = ((drawn.width() - 192) / 2, (drawn.height() - 96) / 2);
            let shown = pixels(image, Format::Jpeg).to_rgb8();
            for (x, y) in [(48, 24), (144, 24), (48, 72), (144, 72)] {
                let (got, want) = (drawn.get_pixel(left + x, top + y), shown.get_pixel(x, y));
                assert!(got.0.iter().zip(want.0).all(|(a, b)| a.abs_diff(b) <= 4), "{name} {paper:?} at {x},{y}: {got:?}, wanted {want:?}");
            }
            assert!(paper == Paper::Image || drawn.get_pixel(5, 5) == &Rgb([255, 255, 255]));
        }
    }
    // A real profile: poppler gives the colours of a screen in sRGB, those of the picture as they
    // are with the profile of sRGB, brought there from Display P3 with that.
    let (srgb, p3) = (moxcms::ColorProfile::new_srgb().encode().unwrap(), moxcms::ColorProfile::new_display_p3().encode().unwrap());
    let soft = RgbImage::from_fn(192, 96, |x, y| Rgb([if x < 96 { 200 } else { 110 }, if y < 48 { 100 } else { 170 }, 120]));
    for (name, icc, wide) in [("sRGB", include_bytes!("../../../assets/icc/sRGB-v2-micro.icc").to_vec(), false), ("sRGB made", srgb, false), ("Display P3", p3, true)] {
        for o in [options(), lossless()] {
            let original = original_with(ImageRgb8(soft.clone()), None, Some(icc.clone()), None, None);
            std::fs::write(dir.join("p.pdf"), original.encode(&Options { pdf_paper: Paper::Image, jpeg_quality: 95, ..o }).unwrap()).unwrap();
            let list = run("pdfimages", &["-list", "p.pdf"]);
            assert_eq!(list.lines().nth(2).unwrap().split_whitespace().nth(5), Some("icc"), "{name}: {list}");
            run("pdftoppm", &["-r", "96", "-png", "-singlefile", "p.pdf", "p"]);
            let drawn = image::open(dir.join("p.png")).unwrap().to_rgb8();
            for (x, y) in [(48, 24), (144, 24), (48, 72), (144, 72)] {
                let (got, own) = (drawn.get_pixel(x, y), soft.get_pixel(x, y));
                let want = if wide { p3_to_srgb(own.0) } else { own.0 };
                let far = |a: [u8; 3], b: [u8; 3]| a.iter().zip(b).map(|(a, b)| a.abs_diff(b)).max().unwrap();
                println!("{name}, without loss {}: {:?} drawn {:?}, wanted {want:?}", o.pdf_lossless, own.0, got.0);
                // The most vivid of them, as grey is the same in both.
                assert!(!wide || own.0 != [200, 100, 120] || far(want, own.0) > 8, "the profile would not be seen");
                assert!(far(got.0, want) <= 4, "{name} at {x},{y}: {got:?}, wanted {want:?}");
            }
        }
    }
    // The JPEG taken out has its metadata.
    let original = with_a_place(colour);
    std::fs::write(dir.join("b.pdf"), original.encode(&options()).unwrap()).unwrap();
    run("pdfimages", &["-j", "b.pdf", "b"]);
    let jpeg = std::fs::read(dir.join("b-000.jpg")).unwrap();
    assert_eq!(Original::with_meta(original.image.clone(), &jpeg).exif, original.exif);
    // The EXIF of a page without loss, said again in the XMP, by the names exiftool knows.
    let original = Original { xmp: None, ..original };
    std::fs::write(dir.join("c.pdf"), original.encode(&lossless()).unwrap()).unwrap();
    let told = run("exiftool", &["-s", "-n", "-XMP:Make", "-XMP:DateTimeOriginal", "-XMP:GPSLatitude", "-XMP:GPSLongitude", "c.pdf"]);
    let place = |n: u32| format!("{:.6}", f64::from(n) / 1_000_003.0);
    for text in ["MadeUpMaker", "2001:02:03 04:05:06", &place(LATITUDE), &format!("-{}", place(LONGITUDE))] {
        assert!(told.contains(&text[..text.len() - 1]), "{text}: {told}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
