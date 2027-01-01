//! Made-up pictures of 30 × 20, turned by their orientation: the panel, the grid and the viewer's
//! status bar say one size.

use exif::{Field, In, Tag, Value};
use image::DynamicImage;

use crate::encode::{Format, Options, Original};
use crate::meta::Meta;
use crate::transform::Turn;

/// Width and height in the metadata panel.
fn panel(bytes: &[u8], name: &str) -> Option<[u32; 2]> {
    let meta: Meta = crate::meta::read_file_with(bytes, name, None)?;
    let px = |label: &str| meta.fields.iter().find(|f| f.1 == label)?.2.parse::<u32>().ok();
    Some([px("meta-width")?, px("meta-height")?])
}

/// The size in the viewer's status bar.
fn bar(bytes: &[u8], name: &str) -> Result<[u32; 2], String> {
    let image = crate::decode::decode(bytes, name)?;
    Ok(crate::decode::own_size(&image).unwrap_or(image.resolution().map(|s| s as u32)))
}

/// The size under the thumbnail.
fn grid(bytes: &[u8], name: &str) -> Result<[u32; 2], String> {
    let (thumb, own) = crate::decode::thumbnail_sized(bytes, name, crate::loader::THUMB_SIDE)?;
    crate::thumb_details::Info::of(bytes, name, (thumb.width(), thumb.height()), own).pixels.ok_or("no size".into())
}

/// Not one colour, so that no decoder takes it for an empty picture.
fn picture() -> DynamicImage {
    DynamicImage::ImageRgb8(image::RgbImage::from_fn(30, 20, |x, y| image::Rgb([x as u8 * 8, y as u8 * 12, 90])))
}

/// An EXIF with this orientation and, if given, these sizes written by the camera.
fn exif_block(orientation: u16, size: Option<[u32; 2]>) -> Vec<u8> {
    let field = |tag, value| Field { tag, ifd_num: In::PRIMARY, value };
    let mut fields = vec![field(Tag::Orientation, Value::Short(vec![orientation]))];
    if let Some([w, h]) = size {
        fields.extend([field(Tag::PixelXDimension, Value::Long(vec![w])), field(Tag::PixelYDimension, Value::Long(vec![h]))]);
    }
    crate::meta::write_exif(&fields, true).unwrap()
}

/// `picture` with that EXIF, as `image` writes it (EyeCanSee's own files are always upright).
fn with_exif(format: Format, exif: Vec<u8>) -> Vec<u8> {
    use image::ImageEncoder;
    use image::codecs::{avif::AvifEncoder, jpeg::JpegEncoder, png::PngEncoder, webp::WebPEncoder};
    let (img, mut out) = (picture().into_rgb8(), Vec::new());
    fn write(mut e: impl ImageEncoder, exif: Vec<u8>, img: &image::RgbImage) {
        e.set_exif_metadata(exif).unwrap();
        e.write_image(img, img.width(), img.height(), image::ExtendedColorType::Rgb8).unwrap();
    }
    match format {
        Format::Jpeg => write(JpegEncoder::new(&mut out), exif, &img),
        Format::Png => write(PngEncoder::new(&mut out), exif, &img),
        Format::Webp => write(WebPEncoder::new_lossless(&mut out), exif, &img),
        Format::Avif => write(AvifEncoder::new_with_speed_quality(&mut out, 10, 80), exif, &img),
        _ => unreachable!(),
    }
    out
}

/// The three places say `size`.
fn say(bytes: &[u8], name: &str, size: [u32; 2], what: &str) {
    assert_eq!((panel(bytes, name), grid(bytes, name), bar(bytes, name)), (Some(size), Ok(size), Ok(size)), "{what}: panel, grid, status bar");
}

/// D238: Save turns a TIFF by its orientation alone, and the panel said 30 × 20 of a page shown
/// 20 × 30. Turned twice or upside down it keeps its sides.
#[test]
fn a_tiff_turned_and_saved() {
    let tiff = Original::with_meta(picture(), &[]).encode(&Options { format: Format::Tiff, ..Options::default() }).unwrap();
    say(&tiff, "a.tif", [30, 20], "as made");
    let quarter = Turn::default().then(crate::transform::Op::Cw);
    let once = crate::save_back::turned_file(&tiff, "a.tif", quarter).unwrap().0;
    assert_eq!(crate::decode::header(&once, "a.tif").unwrap().size, [30, 20], "only its orientation changed");
    say(&once, "a.tif", [20, 30], "a quarter");
    let twice = crate::save_back::turned_file(&once, "a.tif", quarter).unwrap().0;
    say(&twice, "a.tif", [30, 20], "two quarters");
}

/// The photo of a phone held upright: stored lying, turned by its EXIF. The sizes in the EXIF are
/// those stored; left there by a program that changed the picture they are not even those.
#[test]
fn photos_turned_by_their_exif() {
    for format in [Format::Jpeg, Format::Png, Format::Webp] {
        let name = format!("a.{}", format.ext());
        for (o, size) in [(1, [30, 20]), (3, [30, 20]), (5, [20, 30]), (6, [20, 30]), (7, [20, 30]), (8, [20, 30])] {
            for written in [None, Some([30, 20]), Some([4000, 3000])] {
                say(&with_exif(format, exif_block(o, written)), &name, size, &format!("{name}, orientation {o}, EXIF {written:?}"));
            }
        }
    }
}

/// Reading again after the audit 0.80.0, R34.2: a WebP or a PNG whose EXIF begins as in a JPEG is
/// turned by it too, and so its copy, whose EXIF says "upright", is upright.
#[test]
fn turned_by_an_exif_written_as_in_a_jpeg() {
    use image::{ImageDecoder, ImageReader};
    for format in [Format::Png, Format::Webp] {
        let name = format!("a.{}", format.ext());
        for (o, size) in [(1, [30, 20]), (3, [30, 20]), (6, [20, 30]), (8, [20, 30])] {
            let bytes = with_exif(format, [&b"Exif\0\0"[..], &exif_block(o, None)].concat());
            say(&bytes, &name, size, &format!("{name}, orientation {o}"));
            let shown = crate::decode::decode_full(&bytes, &name).unwrap();
            let plain = crate::decode::decode_full(&with_exif(format, exif_block(o, None)), &name).unwrap();
            assert_eq!(shown.to_rgb8(), plain.to_rgb8(), "{name}, orientation {o}");
            let copy = Original::with_meta_of(shown, &bytes, &name).encode(&Options { format, ..Options::default() }).unwrap();
            let mut d = ImageReader::new(std::io::Cursor::new(&copy)).with_guessed_format().unwrap().into_decoder().unwrap();
            assert_eq!((<[u32; 2]>::from(d.dimensions()), d.orientation().unwrap()), (size, image::metadata::Orientation::NoTransforms), "the copy of {name}, orientation {o}");
        }
    }
}

/// A HEIF file is turned by its container and never by its EXIF: not turned twice.
#[cfg(feature = "heif")]
#[test]
fn an_avif_is_not_turned_by_its_exif() {
    say(&with_exif(Format::Avif, exif_block(6, Some([30, 20]))), "a.avif", [30, 20], "EXIF 6");
}

/// The codestream of a grey JPEG XL stored 30 × 20 and turned by a quarter in its own header
/// (ImageMagick 7.1.2, from a JPEG with EXIF orientation 6).
const JXL_TURNED: [u8; 72] = [
    0xff, 0x0a, 0x98, 0x40, 0x0b, 0x24, 0xc5, 0x2d, 0x01, 0x00, 0x13, 0x88, 0x02, 0x00, 0xe0, 0x00, 0xb5, 0x9f, 0x20, 0x00, 0x00, 0x15, 0x2a, 0xa3,
    0x8c, 0x1b, 0xbc, 0x9c, 0xeb, 0xf9, 0xf2, 0x43, 0x87, 0xc5, 0xb4, 0x8d, 0xeb, 0x0c, 0x6d, 0xb5, 0x6d, 0x61, 0x09, 0x63, 0xb3, 0xbd, 0x30, 0x48,
    0x48, 0x38, 0x43, 0xd9, 0x4d, 0x3d, 0x50, 0xf3, 0xb4, 0x0c, 0x00, 0x00, 0x00, 0x00, 0x64, 0x38, 0xdb, 0x0d, 0x32, 0x54, 0x6a, 0xa6, 0x92, 0x04,
];

/// JXLGIR: a JPEG XL turned by its codestream, with an EXIF beside it that says so too, before the picture or
/// after it, its TIFF data at once or after "Exif\0\0" (as ImageMagick writes it): turned once, the same
/// picture as without the EXIF, in the panel, the grid and the viewer. Turned twice where it was before.
#[test]
fn a_jpeg_xl_is_turned_once() {
    let boxed = |kind: &[u8; 4], data: &[u8]| [&(8 + data.len() as u32).to_be_bytes()[..], kind, data].concat();
    let start = [&b"\0\0\0\x0CJXL \r\n\x87\n"[..], &boxed(b"ftyp", b"jxl \0\0\0\0jxl ")].concat();
    let plain = [&start[..], &boxed(b"jxlc", &JXL_TURNED)].concat();
    say(&plain, "a.jxl", [20, 30], "no EXIF");
    let pixels = |bytes: &[u8]| crate::decode::decode_full(bytes, "a.jxl").unwrap().to_rgb8();
    let once = pixels(&plain);
    for o in [3, 5, 6, 7, 8] {
        for before in [&b""[..], b"Exif\0\0"] {
            let exif = [&(before.len() as u32).to_be_bytes()[..], before, &exif_block(o, Some([30, 20]))].concat();
            let (exif, code) = (boxed(b"Exif", &exif), boxed(b"jxlc", &JXL_TURNED));
            for (place, bytes) in [("first", [&start[..], &exif, &code].concat()), ("last", [&start[..], &code, &exif].concat())] {
                let what = format!("EXIF {o} {place}, after {before:?}");
                say(&bytes, "a.jxl", [20, 30], &what);
                assert!(pixels(&bytes) == once, "{what}: another picture");
            }
        }
    }
}

/// QUADR: a photo almost square, turned by its EXIF: its thumbnail is square, and does not tell which side is
/// the longer one. What the cache kept of one before, maybe swapped, is read again.
#[test]
fn almost_square_photos_turned_by_their_exif() {
    use crate::thumb_details::Info;
    let img = image::RgbImage::from_fn(600, 599, |x, y| image::Rgb([(x / 4) as u8, (y / 4) as u8, 90]));
    for (o, size) in [(1, [600, 599]), (3, [600, 599]), (6, [599, 600]), (8, [599, 600])] {
        let mut bytes = Vec::new();
        let mut e = image::codecs::jpeg::JpegEncoder::new(&mut bytes);
        image::ImageEncoder::set_exif_metadata(&mut e, exif_block(o, None)).unwrap();
        image::ImageEncoder::write_image(e, &img, 600, 599, image::ExtendedColorType::Rgb8).unwrap();
        let (thumb, _) = crate::decode::thumbnail_sized(&bytes, "a.jpg", crate::loader::THUMB_SIDE).unwrap();
        assert_eq!(thumb.width(), thumb.height(), "the thumbnail tells them apart");
        say(&bytes, "a.jpg", size, &format!("orientation {o}"));
        let info = Info::of(&bytes, "a.jpg", (thumb.width(), thumb.height()), None);
        assert_eq!(Info::from_json(&info.to_json()), Some(info), "orientation {o}: read again each time");
    }
    assert_eq!(Info::from_json(r#"{"pixels":[4000,3999]}"#), None, "kept as it was before");
    for sure in ["[4000,4000]", "[4000,3000]", "[200,199]"] {
        assert!(Info::from_json(&format!(r#"{{"pixels":{sure}}}"#)).is_some(), "{sure} read again");
    }
}

/// A name that is not of what is inside: the size is of the picture shown.
#[test]
fn under_another_name() {
    say(&with_exif(Format::Jpeg, exif_block(6, Some([30, 20]))), "a.png", [20, 30], "a JPEG called .png");
    #[cfg(feature = "heif")]
    say(&with_exif(Format::Avif, exif_block(6, Some([30, 20]))), "a.jpg", [30, 20], "an AVIF called .jpg");
}

/// Sizes only in the EXIF, of a file whose header is not read: turned as the EXIF says.
#[test]
fn sizes_only_in_the_exif() {
    for (o, size) in [(1, [30, 20]), (6, [20, 30])] {
        assert_eq!(panel(&exif_block(o, Some([30, 20])), "a.jpg"), Some(size), "orientation {o}");
    }
}

/// Every picture under `EYECANSEE_SAMPLES` (the private collection, `notes/test-files`): the
/// panel's size against the viewer's status bar and the grid's, those that differ listed.
/// `EYECANSEE_SAMPLES=… cargo test --no-default-features --features heif,magick one_size_live -- --ignored --nocapture`
#[test]
#[ignore = "files of your own: EYECANSEE_SAMPLES"]
fn one_size_live() {
    let mut dirs = vec![std::path::PathBuf::from(std::env::var("EYECANSEE_SAMPLES").expect("EYECANSEE_SAMPLES"))];
    let mut files = Vec::new();
    while let Some(d) = dirs.pop() {
        for p in std::fs::read_dir(d).unwrap().flatten().map(|e| e.path()) {
            match p.is_dir() {
                true => dirs.push(p),
                false if crate::decode::is_image(&p.to_string_lossy()) => files.push(p),
                false => {}
            }
        }
    }
    files.sort();
    let (mut same, mut none, mut wrong) = (0, 0, Vec::new());
    for p in files {
        let (bytes, name) = (std::fs::read(&p).unwrap(), p.to_string_lossy().into_owned());
        let sizes = std::panic::catch_unwind(|| (panel(&bytes, &name), grid(&bytes, &name), bar(&bytes, &name)));
        let line = format!("{sizes:?}\t{name}");
        println!("{line}");
        match sizes {
            Ok((Some(p), Ok(g), Ok(b))) if p == g && p == b => same += 1,
            // Not opened, or a format whose header is not read: the panel has no size.
            Ok((None, ..)) | Ok((_, _, Err(_))) => none += 1,
            _ => wrong.push(line),
        }
    }
    println!("{same} alike, {none} without a size to compare, {} different", wrong.len());
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}
