//! TD3: the picture inside a photo stands for it only when it can; every other case falls back
//! to the whole photo (`None`). The photos are made here: plain colours, made-up sizes.

use std::io::Cursor;

use exif::{Field, In, Tag, Value};
use image::{Rgb, RgbImage};

use super::*;

/// A JPEG of `w` x `h` in one colour; `band` black rows at the top and at the bottom.
pub(crate) fn jpeg(w: u32, h: u32, colour: [u8; 3], band: u32) -> Vec<u8> {
    let img = RgbImage::from_fn(w, h, |_, y| if y < band || y >= h - band { Rgb([0, 0, 0]) } else { Rgb(colour) });
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 90).encode_image(&img).unwrap();
    out
}

/// What a photo's EXIF holds, for `photo`.
pub(crate) struct Inside<'a> {
    /// The picture inside (IFD1), as its bytes.
    pub thumb: Option<&'a [u8]>,
    pub orientation: u16,
    /// PixelXDimension and PixelYDimension.
    pub pixels: Option<(u32, u32)>,
}

/// A JPEG photo: `main` with an EXIF segment holding `inside`, put after its start marker, as a
/// phone writes it. Also where that segment ends.
pub(crate) fn photo(main: &[u8], inside: &Inside) -> (Vec<u8>, usize) {
    let mut fields = vec![Field { tag: Tag::Orientation, ifd_num: In::PRIMARY, value: Value::Short(vec![inside.orientation]) }];
    if let Some((w, h)) = inside.pixels {
        fields.push(Field { tag: Tag::PixelXDimension, ifd_num: In::PRIMARY, value: Value::Long(vec![w]) });
        fields.push(Field { tag: Tag::PixelYDimension, ifd_num: In::PRIMARY, value: Value::Long(vec![h]) });
    }
    let mut writer = exif::experimental::Writer::new();
    for f in &fields {
        writer.push_field(f);
    }
    if let Some(t) = inside.thumb {
        writer.set_jpeg(t, In::THUMBNAIL);
    }
    let mut tiff = Cursor::new(Vec::new());
    writer.write(&mut tiff, false).unwrap();
    let tiff = tiff.into_inner();
    let mut out = vec![0xFF, 0xD8, 0xFF, 0xE1];
    out.extend_from_slice(&u16::try_from(2 + 6 + tiff.len()).unwrap().to_be_bytes());
    out.extend_from_slice(b"Exif\0\0");
    out.extend_from_slice(&tiff);
    let end = out.len();
    out.extend_from_slice(&main[2..]);
    (out, end)
}

const RED: [u8; 3] = [220, 30, 30];
const BLUE: [u8; 3] = [30, 30, 220];

/// A blue photo of `w` x `h` with `inside`.
fn blue_photo(w: u32, h: u32, inside: &Inside) -> Vec<u8> {
    photo(&jpeg(w, h, BLUE, 0), inside).0
}

fn with(thumb: &[u8]) -> Inside<'_> {
    Inside { thumb: Some(thumb), orientation: 1, pixels: None }
}

#[test]
fn td3_the_picture_inside_stands_for_the_photo() {
    let thumb = jpeg(320, 240, RED, 0);
    let (img, own) = from_head(&blue_photo(640, 480, &with(&thumb)), 256).expect("taken");
    assert_eq!((img.width(), img.height(), own), (320, 240, [640, 480]));
    let p = img.to_rgb8().get_pixel(160, 120).0;
    assert!(p[0] > 150 && p[2] < 100, "the picture inside, not the photo: {p:?}");
}

#[test]
fn td3_a_photo_turned_turns_its_picture_and_its_size() {
    let thumb = jpeg(320, 240, RED, 0);
    let inside = Inside { orientation: 6, ..with(&thumb) };
    let (img, own) = from_head(&blue_photo(640, 480, &inside), 256).expect("taken");
    assert_eq!((img.width(), img.height(), own), (240, 320, [480, 640]));
}

#[test]
fn td3_no_picture_inside_falls_back() {
    let inside = Inside { thumb: None, orientation: 1, pixels: None };
    assert!(from_head(&blue_photo(640, 480, &inside), 256).is_none());
    // No EXIF at all, or not a JPEG.
    assert!(from_head(&jpeg(640, 480, BLUE, 0), 256).is_none());
    assert!(from_head(b"\x89PNG\r\n\x1a\n not a jpeg", 256).is_none());
}

#[test]
fn td3_a_picture_inside_too_small_falls_back() {
    let thumb = jpeg(160, 120, RED, 0);
    assert!(from_head(&blue_photo(640, 480, &with(&thumb)), 256).is_none());
}

#[test]
fn td3_a_picture_inside_with_black_bands_falls_back() {
    // Another shape: a 4:3 picture for a 16:9 photo, bands around it.
    let thumb = jpeg(320, 240, RED, 0);
    assert!(from_head(&blue_photo(640, 360, &with(&thumb)), 256).is_none());
    // The photo's shape, but with bands inside it.
    let banded = jpeg(320, 240, RED, 30);
    assert!(from_head(&blue_photo(640, 480, &with(&banded)), 256).is_none());
}

#[test]
fn td3_a_damaged_picture_inside_falls_back() {
    // Not a JPEG.
    let junk = vec![0x5Au8; 3000];
    assert!(from_head(&blue_photo(640, 480, &with(&junk)), 256).is_none(), "not a JPEG");
    // Cut short: the second half of the picture missing.
    let thumb = jpeg(320, 240, RED, 0);
    assert!(from_head(&blue_photo(640, 480, &with(&thumb[..thumb.len() / 2])), 256).is_none(), "cut short");
    // A size beyond the photo's.
    let big = jpeg(1280, 960, RED, 0);
    assert!(from_head(&blue_photo(640, 480, &with(&big)), 256).is_none(), "bigger than the photo");
    // The start read ends inside the EXIF segment.
    let (whole, end) = photo(&jpeg(640, 480, BLUE, 0), &with(&thumb));
    assert!(from_head(&whole[..end - 100], 256).is_none(), "EXIF cut by the end of the start read");
}

#[test]
fn td3_the_photo_size_from_exif_when_the_start_ends_before_its_frame() {
    let thumb = jpeg(320, 240, RED, 0);
    let main = jpeg(640, 480, BLUE, 0);
    let (said, end) = photo(&main, &Inside { pixels: Some((640, 480)), ..with(&thumb) });
    let (_, own) = from_head(&said[..end], 256).expect("size from EXIF");
    assert_eq!(own, [640, 480]);
    // Said nowhere: its proportions cannot be checked.
    let (unsaid, end) = photo(&main, &with(&thumb));
    assert!(from_head(&unsaid[..end], 256).is_none());
}

#[test]
fn td3_only_jpegs_are_read_for_it() {
    assert!(named("DCIM/Camera/IMG_1.JPG") && named("a.jpeg") && named("b.jpg"));
    assert!(!named("c.png") && !named("d.heic") && !named("e.jpg.xmp"));
}

/// Audit M30.5, E30b.d5: a picture inside that says it is large is not decoded, whatever the photo
/// says of itself: a few KB asked for tens of MB, for each photo of a folder.
#[test]
fn a_picture_inside_said_large_is_not_decoded() {
    // The two JPEGs small, only their sizes changed (made up).
    let said = |mut jpeg: Vec<u8>, w: u16, h: u16| {
        let at = crate::binary::find(&jpeg, &[0xFF, 0xC0]).unwrap() + 5;
        jpeg[at..at + 4].copy_from_slice(&[h.to_be_bytes(), w.to_be_bytes()].concat());
        jpeg
    };
    let thumb = said(jpeg(320, 240, RED, 0), 5000, 3750);
    let bytes = photo(&said(jpeg(640, 480, BLUE, 0), 5000, 3750), &with(&thumb)).0;
    let (got, most) = crate::test_alloc::peak(|| from_head(&bytes, 256).is_some());
    assert!(!got && most < 4 << 20, "taken: {got}, {most} bytes");
}
