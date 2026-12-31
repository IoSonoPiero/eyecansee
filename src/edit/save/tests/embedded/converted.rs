//! Convert, when it cuts the photo to a size: as after an edit, no picture of the original stays in
//! the metadata (29/12). Resized, turned, in another format or with nothing to cut, all of it stays.

use super::*;
use crate::batch::{Job, Size, convert_with};
use crate::transform::Turn;

/// Cuts a photo of 64 × 48, or a half of it.
const CUT: Size = Size::Crop(20, 40);

const NAMED: [&str; 4] = ["GImage:Data in the XMP", "a picture in the maker note", "a picture in a plug-in's resource of the Photoshop block (4000)", "a picture in the comment"];

/// A made-up photo of 64 × 48 with the pictures `p` in the places `NAMED`, an author, a date, a
/// place in the open sea and a colour profile, as `format`; and its name.
fn photo(p: &[Vec<u8>], format: Format) -> (Vec<u8>, String) {
    let rational = |v: &[u32]| Value::Rational(v.iter().map(|&num| exif::Rational { num, denom: 1 }).collect());
    let fields = [
        maker_note(b"Nikon\0\x02\0\0\0", &p[1]),
        field(Tag::DateTimeOriginal, Value::Ascii(vec![b"2001:02:03 04:05:06".to_vec()])),
        field(Tag::GPSLatitudeRef, Value::Ascii(vec![b"N".to_vec()])),
        field(Tag::GPSLatitude, rational(&[12, 20, 0])),
        field(Tag::GPSLongitudeRef, Value::Ascii(vec![b"E".to_vec()])),
        field(Tag::GPSLongitude, rational(&[67, 52, 0])),
    ];
    let irb = [resource(4000, &p[2]), irb_of_iim(&[0x1C, 2, 80, 0, 3, b'A', b'n', b'n'])].concat();
    let blocks = [
        exif_segment(&exif_block(&fields, None, &[])),
        xmp_segment(&packet(&format!("GImage:Data=\"{}\"", b64(&p[0])), "")),
        segment(0xE2, &[&b"ICC_PROFILE\0\x01\x01"[..], include_bytes!("../../../../../assets/icc/AdobeCompat-v2.icc")].concat()),
        segment(0xED, &[JPEG_PHOTOSHOP, &irb].concat()),
        segment(0xFE, b64(&p[3]).as_bytes()),
    ];
    let jpeg = jpeg_with(&blocks, &[]);
    if format == Format::Jpeg {
        return (jpeg, "a.jpg".into());
    }
    let original = Original::with_meta_of(crate::decode::decode_full(&jpeg, "a.jpg").unwrap(), &jpeg, "a.jpg");
    (original.encode(&Options { format, webp_lossless: true, ..Options::default() }).unwrap(), format!("a.{}", format.ext()))
}

fn job(format: Option<Format>, size: Size, meta: Keep) -> Job {
    Job { format, size, options: Options { format: format.unwrap_or(Format::Jpeg), meta, ..Options::default() }, ..Default::default() }
}

fn made(bytes: &[u8], name: &str, job: &Job) -> Vec<u8> {
    convert_with(bytes, name, job, &|_| None, None).unwrap().1
}

/// Those of `names` whose picture of `p` is in `file`.
fn held<'a>(file: &[u8], names: &[&'a str], p: &[Vec<u8>]) -> Vec<&'a str> {
    names.iter().zip(p).filter(|(_, p)| holds(file, p)).map(|(n, _)| *n).collect()
}

fn signed_anywhere(file: &[u8]) -> bool {
    places(file).iter().any(|p| find(p, b"<rdf:li>Ann</rdf:li>").is_some())
}

/// Every way a photo is written, its own format and another: cut, nothing of the original's
/// pictures; not cut, what the same conversion kept before (all of it in a JPEG).
#[test]
fn cut_by_convert_no_picture_is_left() {
    let p = pictures(200, 4);
    let mut all = Vec::new();
    let mut check = |bytes: &[u8], name: &str, format: Option<Format>| {
        for (size, turn) in [(CUT, Turn::default()), (CUT, Turn::default().then(Op::Cw)), (Size::Percent(50), Turn::default()), (Size::Crop(40, 30), Turn::default()), (Size::Percent(50), Turn::default().then(Op::Cw))] {
            for keep in [Keep::All, Keep::NoPlace] {
                let what = format!("{name} to {format:?}, {size:?}, turned {turn:?}, metadata {keep:?}");
                let out = made(bytes, name, &Job { turn, ..job(format, size, keep) });
                let held = held(&out, &NAMED, &p);
                if size == CUT {
                    all.extend(held.iter().map(|h| format!("{what}: {h}")));
                } else {
                    assert!(held.contains(&NAMED[0]), "{what}: not cut, only {held:?}");
                    assert!(name != "a.jpg" || !format.is_none_or(|f| f == Format::Jpeg) || held.len() == NAMED.len(), "{what}: not cut, only {held:?}");
                }
            }
        }
    };
    let (jpeg, name) = photo(&p, Format::Jpeg);
    for format in [Format::Jpeg, Format::Png, Format::Webp, Format::Avif, Format::Tiff, Format::Pdf] {
        check(&jpeg, &name, Some(format));
    }
    for own in [Format::Jpeg, Format::Png, Format::Webp, Format::Avif, Format::Tiff] {
        let (bytes, name) = photo(&p, own);
        check(&bytes, &name, None);
    }
    none_left(all);
}

/// Cut, the photo still says when, where and by whom it was taken, with its colour profile; the
/// place only when it was asked for.
#[test]
fn cut_by_convert_keeps_the_shot() {
    let p = pictures(210, 4);
    let (jpeg, name) = photo(&p, Format::Jpeg);
    for format in [Format::Jpeg, Format::Png, Format::Webp, Format::Tiff] {
        for keep in [Keep::All, Keep::NoPlace] {
            let out = made(&jpeg, &name, &job(Some(format), CUT, keep));
            let what = format!("{format:?}, metadata {keep:?}");
            assert_eq!(crate::decode::decode_full(&out, &format!("a.{}", format.ext())).unwrap().dimensions(), (20, 40), "{what}");
            let exif = exif::Reader::new().read_from_container(&mut Cursor::new(&out)).unwrap();
            assert!(exif.get_field(Tag::DateTimeOriginal, In::PRIMARY).is_some(), "{what}: the date");
            assert_eq!(exif.get_field(Tag::GPSLatitude, In::PRIMARY).is_some(), keep == Keep::All, "{what}: the place");
            assert!(signed_anywhere(&out), "{what}: the author");
            assert_eq!(profile(&out).as_deref(), Some(&include_bytes!("../../../../../assets/icc/AdobeCompat-v2.icc")[..]), "{what}: the colour profile");
        }
    }
}

/// An Ultra HDR photo cut stays one, with only the segments it needs; resized it keeps them all.
/// The small trailer of a Samsung photo goes with a cut too.
#[test]
fn cut_by_convert_ultra_hdr_and_samsung() {
    let p = pictures(220, 5);
    let (bytes, iso) = ultra_hdr_with(&p);
    let names = [&OTHER[..], &["GImage:Data in the XMP"]].concat();
    let mut all = Vec::new();
    for format in [None, Some(Format::Jpeg)] {
        for (size, keep) in [(Size::Crop(16, 16), Keep::All), (Size::Crop(16, 16), Keep::NoPlace), (Size::Percent(50), Keep::All), (Size::Crop(32, 16), Keep::All)] {
            let out = made(&bytes, "a.jpg", &job(format, size, keep));
            let what = format!("Ultra HDR to {format:?}, {size:?}, metadata {keep:?}");
            assert!(crate::ultrahdr::is(&out) && find(&out, &iso).is_some(), "{what}: still Ultra HDR");
            let held = held(&out, &names, &p);
            if size == Size::Crop(16, 16) {
                all.extend(held.iter().map(|h| format!("{what}: {h}")));
            } else {
                assert_eq!(held, names, "{what}: not cut");
            }
        }
    }
    let tail = crate::save_back::tests::SAMSUNG_TAIL;
    let samsung = jpeg_with(&[], tail);
    for format in [None, Some(Format::Jpeg)] {
        assert!(!made(&samsung, "a.jpg", &job(format, CUT, Keep::All)).ends_with(tail), "{format:?}: cut");
        assert!(made(&samsung, "a.jpg", &job(format, Size::Crop(40, 30), Keep::All)).ends_with(tail), "{format:?}: not cut");
    }
    none_left(all);
}

/// The pages of a TIFF, one by one or all in one file, a PDF too.
#[test]
fn cut_by_convert_the_pages_of_a_tiff() {
    use crate::batch::pages::tests::{all, pdf};
    let p = [pictures(230, 4), pictures(234, 4)];
    let pages = p.each_ref().map(|p| photo(p, Format::Tiff).0);
    let bytes = crate::tiff_file::rewrite::join(&pages).unwrap();
    let mut found = Vec::new();
    for size in [CUT, Size::Percent(50)] {
        for format in [None, Some(Format::Tiff), Some(Format::Jpeg), Some(Format::Pdf)] {
            let job = job(format, size, Keep::All);
            let files = if format == Some(Format::Pdf) { vec![pdf(&bytes, "a.tif", &job).unwrap()] } else { all(&bytes, "a.tif", &job).unwrap().into_iter().map(|f| f.1).collect() };
            for (n, p) in p.iter().enumerate() {
                let held: Vec<_> = files.iter().flat_map(|f| held(f, &NAMED, p)).collect();
                if size == CUT {
                    found.extend(held.iter().map(|h| format!("page {} to {format:?}: {h}", n + 1)));
                } else {
                    assert!(held.contains(&NAMED[0]), "page {} to {format:?}, not cut: only {held:?}", n + 1);
                }
            }
        }
    }
    none_left(found);
}

/// A PSD in its own format, written by ImageMagick: its EXIF, XMP and Photoshop block.
#[cfg(feature = "magick")]
#[test]
fn cut_by_convert_a_psd() {
    let p = pictures(240, 2);
    let psd = crate::psd::encode(&motif(), b"", false).unwrap();
    let exif = exif_block(&[maker_note(b"Nikon\0\x02\0\0\0", &p[1])], None, &[]);
    let resources = [irb_of_iim(&[0x1C, 2, 80, 0, 3, b'A', b'n', b'n']), resource(1058, &exif), resource(1060, packet(&format!("GImage:Data=\"{}\"", b64(&p[0])), "").as_bytes())].concat();
    // The resources come after the header (26 bytes) and the colour data, each with its length.
    let length = |at: usize| u32::from_be_bytes(psd[at..at + 4].try_into().unwrap()) as usize;
    let at = 30 + length(26);
    let bytes = [&psd[..at], &(resources.len() as u32).to_be_bytes(), &resources, &psd[at + 4 + length(at)..]].concat();
    let names = &NAMED[..2];
    let out = |size| made(&bytes, "a.psd", &job(None, size, Keep::All));
    assert_eq!(held(&out(Size::Percent(50)), names, &p), names, "not cut");
    let cut = out(CUT);
    assert!(held(&cut, names, &p).is_empty(), "cut: {:?}", held(&cut, names, &p));
    assert!(find(&cut, b"<rdf:li>Ann</rdf:li>").is_some() && find(&cut, b"TestPhone").is_some(), "the author and the camera");
}
