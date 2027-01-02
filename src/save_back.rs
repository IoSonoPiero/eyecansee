//! Writing an image back over its original in its own format, without the interface: the
//! lossless turns that "Save" writes, the re-encoding after an edit, and whether a file can be
//! written back at all. Split from `encode.rs` on 2026-11-05.

use std::io::Cursor;

use image::DynamicImage;
use image::codecs::{gif, png};

use crate::encode::{Format, Options, Original};
use crate::transform::Turn;

pub(crate) mod pages;

/// The file turned, in its own format: a JPEG without re-encoding when its size allows it,
/// otherwise at quality 95; a TIFF with the same data and another orientation, when it can be; the
/// others encoded again, a lossless WebP still lossless. Also says
/// whether it was encoded again with loss (the confirmation warns about it).
pub fn turned_file(bytes: &[u8], name: &str, turn: Turn) -> Result<(Vec<u8>, bool), String> {
    turned_file_beside(bytes, name, turn, None)
}

/// As `turned_file`, for a copy (Convert and resize, the editor's copy): with the XMP of the
/// photo's `sidecar` (#24) joined to the file's own, as in the copies encoded again.
pub fn turned_file_beside(bytes: &[u8], name: &str, turn: Turn, sidecar: Option<&[u8]>) -> Result<(Vec<u8>, bool), String> {
    let name = &*crate::inside::real_name(bytes, name);
    // A JPEG too large to open is not turned either: libjpeg-turbo would ask for its memory.
    if Format::of_file(name) == Some(Format::Jpeg)
        && let Some(h) = crate::decode::header(bytes, name)
    {
        crate::pixel_limit::check(h.size[0].into(), h.size[1].into())?;
    }
    // A phone photo with an HDR gain map, or a Motion Photo: all of it turned, HDR and video kept.
    if Format::of_file(name) == Some(Format::Jpeg)
        && let Some(r) = crate::ultrahdr::turned(bytes, turn, sidecar)
    {
        return r;
    }
    if Format::of_file(name) == Some(Format::Jpeg)
        && can_turn_in_place(bytes, name)
        && !turn_decodes(bytes, name, turn)
        && let Some(out) = crate::transform::jpeg_lossless(bytes, turn)
    {
        let out = match sidecar {
            Some(side) => crate::meta_write::jpeg_with_sidecar(out, side),
            None => out,
        };
        return Ok((with_samsung_tail(out, bytes), false));
    }
    let mut img = crate::decode::decode_full(bytes, name)?;
    if sidecar.is_none()
        && let Some(out) = pages::plain_turned(bytes, name, turn)
    {
        return Ok((out, false));
    }
    turn.apply(&mut img);
    encoded_beside(bytes, name, img, sidecar, turn, false)
}

/// Whether turning the file `bytes` (all of it) by `turn`, as `turned_file_beside` does it,
/// decodes a picture of it, and so needs the memory of a decoding (#177): every format but JPEG, and
/// a JPEG not turned without re-encoding (its size not whole blocks for that turn, or carrying
/// more than one picture), or the gain map of a phone photo (`gain_decoded`). Save over the original
/// and Convert ask the same.
pub fn turn_decodes(bytes: &[u8], name: &str, turn: Turn) -> bool {
    photo_decoded(bytes, name, turn) || gain_decoded(bytes, turn).is_some()
}

/// `turn_decodes` of the photo alone.
fn photo_decoded(bytes: &[u8], name: &str, turn: Turn) -> bool {
    let name = &*crate::inside::real_name(bytes, name);
    let jpeg = Format::of_file(name) == Some(Format::Jpeg);
    let whole = jpeg && (can_turn_in_place(bytes, name) || crate::ultrahdr::turns_whole(bytes));
    !(whole && crate::transform::jpeg_lossless_fits(bytes, turn.after(crate::transform::exif_turn(bytes))))
}

/// The gain map of the Ultra HDR photo `bytes`, when turning the photo by `turn` decodes it: its
/// sides can be other than whole blocks where those of the photo are, and it larger than the photo.
fn gain_decoded(bytes: &[u8], turn: Turn) -> Option<&[u8]> {
    let (photo, gain) = crate::ultrahdr::split(bytes)?;
    let total = turn.after(crate::transform::exif_turn(photo));
    (!crate::transform::jpeg_lossless_fits(gain, total)).then_some(gain)
}

/// The memory the decoding of the JPEG `gain`, a gain map, needs.
fn gain_need(gain: &[u8]) -> u64 {
    crate::view_memory::estimate(gain, gain.len() as u64, "a.jpg", crate::view_memory::Use::Whole).need
}

/// `gain_need` of the Ultra HDR photo `bytes`, 0 for any other file: what making a copy of another size
/// needs besides the photo.
pub(crate) fn gain_map_need(bytes: &[u8]) -> u64 {
    crate::ultrahdr::split(bytes).map_or(0, |(_, gain)| gain_need(gain))
}

/// The memory editing the Ultra HDR photo `bytes` needs, when over half of `ram`: saved it stays one,
/// and its gain map is decoded besides the photo (`ultrahdr::edited`). `None` for any other file.
pub(crate) fn edit_too_large(bytes: &[u8], ram: u64) -> Option<u64> {
    let gain = Some(gain_map_need(bytes)).filter(|&need| need > 0)?;
    let size = bytes.len() as u64;
    crate::view_memory::estimate(bytes, size, "a.jpg", crate::view_memory::Use::Whole).plus(gain).over_half(bytes.len(), size, "a.jpg", ram)
}

/// The memory turning `bytes` (the start of a file of `size` bytes, or all of it) needs, when
/// the turn decodes them (`turn_decodes`) and that is over half of `ram` (`view_memory`, Piero,
/// 21/11/2026): of a phone photo what is decoded of the two, the photo and its gain map. Of a JPEG
/// only all of it can tell: from its start, nothing yet.
pub fn turn_too_large(bytes: &[u8], size: u64, name: &str, turn: Turn, ram: u64) -> Option<u64> {
    let name = &*crate::inside::real_name(bytes, name);
    if Format::of_file(name) == Some(Format::Jpeg) && (bytes.len() as u64) < size {
        return None;
    }
    let gain = gain_decoded(bytes, turn).map_or(0, gain_need);
    if !photo_decoded(bytes, name, turn) {
        return (gain > 0 && crate::thumb_memory::over_half(gain, ram)).then_some(gain);
    }
    let photo = crate::view_memory::estimate(bytes, size, name, crate::view_memory::Use::Whole);
    photo.plus(gain).over_half(bytes.len(), size, name, ram)
}

/// The file decoded, changed by `edit` and encoded again in its own format: a JPEG at its own
/// quality and subsampling (`encode::jpeg_quality`), a lossless WebP still lossless. Also says whether it lost quality (the confirmation warns about it).
#[cfg(test)]
pub fn edited_file(bytes: &[u8], name: &str, edit: impl FnOnce(&mut DynamicImage)) -> Result<(Vec<u8>, bool), String> {
    let mut img = crate::decode::decode_full(bytes, name)?;
    edit(&mut img);
    encoded_back(bytes, name, img)
}

/// `image` (the file `bytes`, already decoded and changed) encoded again in the file's format,
/// with its metadata, as `edited_file`; the file itself is not decoded again.
#[cfg(test)]
pub fn encoded_back(bytes: &[u8], name: &str, image: DynamicImage) -> Result<(Vec<u8>, bool), String> {
    encoded_beside(bytes, name, image, None, Turn::default(), false)
}

/// The bytes of a WebP written without loss (its `VP8L` chunk): written again without loss.
pub(crate) fn lossless_webp(bytes: &[u8]) -> bool {
    bytes.windows(4).any(|w| w == b"VP8L")
}

/// As `encoded_back`, with the XMP of the photo's `sidecar` added (#24): for a copy in the same
/// format (Convert and resize), not for the file itself, which keeps its sidecar beside it.
/// `turn`: how `image` was turned from the file (upside down, the Photo Sphere tags go, #188);
/// `cut`: a part of it was cut away, and no picture of the whole goes with it (`Original::edited`).
pub fn encoded_beside(bytes: &[u8], name: &str, image: DynamicImage, sidecar: Option<&[u8]>, turn: Turn, cut: bool) -> Result<(Vec<u8>, bool), String> {
    let name = &*crate::inside::real_name(bytes, name);
    // A PSD comes back flattened: "lossy" when there was more than one plain layer.
    if crate::psd::is_psd(name) {
        return Ok((crate::psd::encode_turned(&image, bytes, turn, cut)?, !crate::psd::simple(bytes)));
    }
    let format = Format::of_file(name).filter(|_| can_turn_in_place(bytes, name)).ok_or_else(|| name.to_string())?;
    let webp_lossless = format == Format::Webp && lossless_webp(bytes);
    // A JPEG at its own quality and subsampling: not compressed harder a second time.
    let o = Options { format, jpeg_quality: 95, webp_lossless, ..Default::default() };
    let o = if format == Format::Jpeg { crate::encode::jpeg_quality::like(bytes, o) } else { o };
    // GIF too: its colours are chosen again (at most 256).
    let lossy = matches!(format, Format::Jpeg | Format::Avif | Format::Gif) || (format == Format::Webp && !webp_lossless);
    let out = Original::with_meta_beside(image, bytes, name, sidecar).changed(cut).part(cut).turned(turn).encode(&o)?;
    Ok((if format == Format::Jpeg && !cut { with_samsung_tail(out, bytes) } else { out }, lossy))
}

/// Can the file be turned and written back over itself, losing at most a little quality? Its
/// format must be one EyeCanSee writes, and the file a single picture: not animated (APNG, WebP,
/// AVIF sequence), not several pages (TIFF), not a JPEG carrying more than the picture (the video
/// of a Motion Photo after its end, MPF secondary images or depth maps), which would be lost.
/// The format is the real one, whatever the name says (#440), here and in all of this module.
pub fn can_turn_in_place(bytes: &[u8], name: &str) -> bool {
    let name = &*crate::inside::real_name(bytes, name);
    if crate::psd::is_psd(name) {
        return crate::psd::writable();
    }
    let cursor = || Cursor::new(bytes);
    match Format::of_file(name) {
        Some(Format::Jpeg) => plain_jpeg(bytes),
        Some(Format::Png) => png::PngDecoder::new(cursor()).is_ok_and(|d| d.is_apng().is_ok_and(|a| !a)),
        Some(Format::Webp) => image::codecs::webp::WebPDecoder::new(cursor()).is_ok_and(|d| !d.has_animation()),
        Some(Format::Tiff) => tiff::decoder::Decoder::new(cursor()).is_ok_and(|d| !d.more_images()),
        Some(Format::Avif) => !avif_sequence(bytes),
        // Only the first frame is decoded: an animated GIF would lose the others.
        // A screen beyond the ceiling is not made (`pixel_limit`): such a file does not even open.
        Some(Format::Gif) => gif::GifDecoder::new(cursor()).is_ok_and(|mut d| crate::pixel_limit::checked(&mut d).is_ok() && image::AnimationDecoder::into_frames(d).take(2).count() == 1),
        Some(_) => true,
        None => false,
    }
}

/// A JPEG that ends at its EOI marker (zeros after it are padding), or with Samsung's small
/// trailer after it (`samsung_tail`), and has no MPF segment. libjpeg-turbo drops what follows
/// EOI (tried: 27 bytes after it, gone after a turn): the trailer is put back.
fn plain_jpeg(b: &[u8]) -> bool {
    jpeg_end(b).is_some_and(|(end, mpf)| !mpf && b[end..].iter().all(|&x| x == 0)) || samsung_tail(b).is_some()
}

/// The trailer Samsung's camera writes after a plain photo (SEF, ending in `SEFT`: the UTC time,
/// the country, the capture mode), still true of the photo turned or encoded again (DC3: Save
/// refused every such photo). Not a trailer with pictures or a video in it (portraits, Motion
/// Photos): those are far larger.
pub(crate) fn samsung_tail(b: &[u8]) -> Option<&[u8]> {
    let (end, mpf) = jpeg_end(b)?;
    let tail = &b[end..];
    // ponytail: under 4 KB = metadata only (143 bytes on a Galaxy A54); parse the SEF directory if a small one ever carries a picture.
    (!mpf && tail.ends_with(b"SEFT") && tail.len() < 4096).then_some(tail)
}

/// `out`, a JPEG made from `original`, with the Samsung trailer of `original` after it, if any.
fn with_samsung_tail(mut out: Vec<u8>, original: &[u8]) -> Vec<u8> {
    out.extend_from_slice(samsung_tail(original).unwrap_or_default());
    out
}

/// `out`, the file `options` made from the picture of `original` (the editor's copy, Convert):
/// with the Samsung trailer of `original` after it when it is a JPEG with all the metadata, as
/// the viewer's Save writes it (`with_tail_as`).
pub(crate) fn with_samsung_tail_as(out: Vec<u8>, original: &[u8], options: &Options) -> Vec<u8> {
    with_tail_as(out, samsung_tail(original), options)
}

/// `out` with `tail`, a Samsung trailer (`samsung_tail`), after it when `options` make a JPEG
/// with all the metadata. The trailer holds the country: not without the place, nor without
/// metadata (audit 6/12 E.1).
pub(crate) fn with_tail_as(mut out: Vec<u8>, tail: Option<&[u8]>, options: &Options) -> Vec<u8> {
    if options.format == Format::Jpeg && options.meta == crate::meta_strip::Keep::All {
        out.extend_from_slice(tail.unwrap_or_default());
    }
    out
}

/// Where the picture of a JPEG ends (just after its EOI marker), and whether it has an MPF
/// segment (more pictures after it). `None` if it is not a JPEG that ends.
pub(crate) fn jpeg_end(b: &[u8]) -> Option<(usize, bool)> {
    if !b.starts_with(&[0xFF, 0xD8]) {
        return None;
    }
    let (mut i, mut mpf) = (2, false);
    while i + 1 < b.len() {
        if b[i] != 0xFF {
            return None;
        }
        let marker = b[i + 1];
        match marker {
            0xFF => {
                i += 1; // fill byte
                continue;
            }
            0xD9 => return Some((i + 2, mpf)),
            0x01 | 0xD0..=0xD7 => {
                i += 2;
                continue;
            }
            _ => {}
        }
        let len = b.get(i + 2..i + 4).map(|l| u16::from_be_bytes([l[0], l[1]]) as usize).filter(|l| *l >= 2)?;
        mpf |= marker == 0xE2 && b.get(i + 4..i + 2 + len).is_some_and(|body| body.starts_with(b"MPF\0"));
        i += 2 + len;
        if marker == 0xDA {
            // Coded data, up to the next marker: not a stuffed 0xFF00, not a restart.
            while i + 1 < b.len() && !(b[i] == 0xFF && b[i + 1] != 0 && !(0xD0..=0xD7).contains(&b[i + 1])) {
                i += 1;
            }
        }
    }
    None
}

/// AVIF image sequence: brand "avis" in the ftyp box.
fn avif_sequence(b: &[u8]) -> bool {
    let size = b.get(..4).map_or(0, |s| u32::from_be_bytes([s[0], s[1], s[2], s[3]]) as usize);
    b.get(4..8) == Some(b"ftyp") && b.get(8..size.min(b.len())).is_some_and(|brands| brands.as_chunks::<4>().0.contains(b"avis"))
}

#[cfg(test)]
pub(crate) mod tests {
    use std::io::Cursor;

    use image::codecs::{gif, png};
    use image::DynamicImage;

    use super::can_turn_in_place;
    use crate::encode::tests::{animated_webp, apng, tiff_pages};

    /// What cannot be saved over itself, found inside the file: animations, pages, what a JPEG
    /// carries besides its picture. The plain files of the same formats can.
    #[test]
    fn turn_in_place() {
        let img = DynamicImage::ImageRgb8(image::RgbImage::from_fn(8, 8, |x, y| image::Rgb([x as u8 * 30, y as u8 * 30, 0])));
        let file = |f| {
            let mut v = Vec::new();
            img.write_to(&mut Cursor::new(&mut v), f).unwrap();
            v
        };
        // JPEG: plain, with zero padding, with a video after EOI, with an MPF segment.
        let jpeg = file(image::ImageFormat::Jpeg);
        assert!(can_turn_in_place(&jpeg, "a.jpg"));
        assert!(can_turn_in_place(&[jpeg.as_slice(), &[0; 16]].concat(), "a.jpeg"));
        assert!(!can_turn_in_place(&[jpeg.as_slice(), b"\0\0\0\x18ftypmp42"].concat(), "a.jpg"));
        let mut mpf = jpeg.clone();
        mpf.splice(2..2, [&[0xFF, 0xE2, 0, 10][..], b"MPF\0II*\0"].concat());
        assert!(!can_turn_in_place(&mpf, "a.jpg"));
        // Samsung's small trailer (DC3) yes, a large one (pictures or a video in it) no.
        assert!(can_turn_in_place(&[jpeg.as_slice(), SAMSUNG_TAIL].concat(), "a.jpg"));
        assert!(!can_turn_in_place(&[jpeg.as_slice(), &[7; 5000], SAMSUNG_TAIL].concat(), "a.jpg"));

        let png = file(image::ImageFormat::Png);
        assert!(can_turn_in_place(&png, "a.png"));
        let apng = apng(&png);
        assert!(png::PngDecoder::new(Cursor::new(&apng)).is_ok_and(|d| d.is_apng().unwrap()));
        assert!(!can_turn_in_place(&apng, "a.png"));

        assert!(can_turn_in_place(&file(image::ImageFormat::WebP), "a.webp"));
        let animated = animated_webp(&img);
        assert!(image::codecs::webp::WebPDecoder::new(Cursor::new(&animated)).is_ok_and(|d| d.has_animation()));
        assert!(!can_turn_in_place(&animated, "a.webp"));

        // TIFF of two pages.
        assert!(can_turn_in_place(&file(image::ImageFormat::Tiff), "a.tif"));
        assert!(!can_turn_in_place(&tiff_pages(&img), "a.tiff"));

        // AVIF sequence: brand "avis".
        let ftyp = |major: &[u8]| [&24u32.to_be_bytes()[..], b"ftyp", major, &[0; 4], major, b"mif1"].concat();
        assert!(can_turn_in_place(&ftyp(b"avif"), "a.avif"));
        assert!(!can_turn_in_place(&ftyp(b"avis"), "a.avif"));

        assert!(can_turn_in_place(&file(image::ImageFormat::Gif), "a.gif"));
        let mut animated_gif = Vec::new();
        let frame = || image::Frame::new(img.to_rgba8());
        gif::GifEncoder::new(&mut animated_gif).encode_frames([frame(), frame()]).unwrap();
        assert!(!can_turn_in_place(&animated_gif, "a.gif"));
        // By what it is, not by its name (#440).
        assert!(!can_turn_in_place(&ftyp(b"heic"), "a.heic") && !can_turn_in_place(&ftyp(b"heic"), "a.jpg"));
        assert!(can_turn_in_place(&jpeg, "a.heic"));
    }

    /// A JPEG named `.jfif` or `.jpe` is saved back as a JPEG: turned without re-encoding, still
    /// a JPEG (before, Save refused it: only `.jpg` and `.jpeg` were known).
    #[test]
    fn other_jpeg_names() {
        let img = DynamicImage::ImageRgb8(image::RgbImage::from_fn(32, 16, |x, y| image::Rgb([x as u8 * 8, y as u8 * 16, 0])));
        let mut jpeg = Vec::new();
        img.write_to(&mut Cursor::new(&mut jpeg), image::ImageFormat::Jpeg).unwrap();
        for name in ["a.jfif", "a.JPE"] {
            assert!(can_turn_in_place(&jpeg, name), "{name}");
            let (out, lossy) = super::turned_file(&jpeg, name, crate::transform::Turn::default().then(crate::transform::Op::Cw)).unwrap();
            assert!(!lossy, "{name}");
            assert_eq!(image::guess_format(&out).unwrap(), image::ImageFormat::Jpeg, "{name}");
            assert_eq!(crate::decode::decode_full(&out, name).unwrap().width(), 16, "{name}");
        }
    }

    /// Samsung's trailer of a plain photo, as a Galaxy A54 writes it (the end of its directory cut). The
    /// time and the code of the network are made up, as long as real ones.
    pub(crate) const SAMSUNG_TAIL: &[u8] = b"\0\0\x01\n\x0e\0\0\0Image_UTC_Data1111111111111\0\0\xa1\n\x08\0\0\0MCC_Data000SEFH\x2b\0\0\0SEFT";

    /// A plain photo of a Samsung (DC3): turned and saved with its trailer after it, without
    /// re-encoding (whole blocks) and encoded again (not whole blocks).
    #[test]
    fn samsung_photo_turned_with_its_trailer() {
        let cw = crate::transform::Turn::default().then(crate::transform::Op::Cw);
        for (h, lossless) in [(16, true), (30, false)] {
            let file = [jpeg_of(32, h, turbojpeg::Subsamp::Sub2x2, false).as_slice(), SAMSUNG_TAIL].concat();
            let (out, lossy) = super::turned_file(&file, "a.jpg", cw).unwrap();
            assert_eq!(lossy, !lossless, "{h}");
            assert!(out.ends_with(SAMSUNG_TAIL), "{h}");
            assert_eq!(super::jpeg_end(&out).unwrap().0, out.len() - SAMSUNG_TAIL.len(), "{h}");
            assert_eq!(crate::decode::decode_full(&out, "a.jpg").unwrap().width(), h as u32, "{h}");
        }
    }

    /// A JPEG of `w` × `h` with `subsamp`, its EXIF orientation 6 when `exif6`.
    fn jpeg_of(w: usize, h: usize, subsamp: turbojpeg::Subsamp, exif6: bool) -> Vec<u8> {
        let rgb: Vec<u8> = (0..w * h * 3).map(|i| (i * 7 % 251) as u8).collect();
        let mut c = turbojpeg::Compressor::new().unwrap();
        c.set_subsamp(subsamp).unwrap();
        let mut jpeg = c.compress_to_vec(turbojpeg::Image { pixels: rgb.as_slice(), width: w, pitch: w * 3, height: h, format: turbojpeg::PixelFormat::RGB }).unwrap();
        if exif6 {
            let field = exif::Field { tag: exif::Tag::Orientation, ifd_num: exif::In::PRIMARY, value: exif::Value::Short(vec![6]) };
            let tiff = crate::meta::write_exif(&[field], true).unwrap();
            let app1 = [&[0xFF, 0xE1][..], &((2 + 6 + tiff.len()) as u16).to_be_bytes(), b"Exif\0\0", &tiff].concat();
            jpeg.splice(2..2, app1);
        }
        jpeg
    }

    /// Every turn (with the EXIF orientation done too) × JPEGs of whole blocks or not on each
    /// side, at 4:4:4, 4:2:2 and 4:2:0, a phone's Ultra HDR photo: `turn_decodes` says what
    /// `turned_file` does, a turn without re-encoding when it says no (#177: only a decoding asks
    /// for its memory). Every other format decodes.
    #[test]
    fn turn_decodes_as_turned_file() {
        use crate::transform::{Op, Turn};
        let t = Turn::default();
        let turns = [t, t.then(Op::Cw), t.then(Op::Half), t.then(Op::Ccw), t.then(Op::FlipH), t.then(Op::FlipV), t.then(Op::FlipH).then(Op::Cw), t.then(Op::FlipH).then(Op::Ccw)];
        let (mut lossless, mut decoded) = (0, 0);
        for subsamp in [turbojpeg::Subsamp::None, turbojpeg::Subsamp::Sub2x1, turbojpeg::Subsamp::Sub2x2] {
            for (w, h) in [(32, 32), (36, 32), (32, 40), (40, 36)] {
                for exif6 in [false, true] {
                    let jpeg = jpeg_of(w, h, subsamp, exif6);
                    for turn in turns {
                        let (_, lossy) = super::turned_file(&jpeg, "a.jpg", turn).unwrap();
                        assert_eq!(super::turn_decodes(&jpeg, "a.jpg", turn), lossy, "{subsamp:?} {w}x{h} exif6 {exif6} {turn:?}");
                        if lossy { decoded += 1 } else { lossless += 1 }
                    }
                }
            }
        }
        assert!(lossless > 0 && decoded > 0, "{lossless} {decoded}");
        // Photo and gain map each of whole blocks or not.
        for (w, h) in [(64, 48), (68, 44)] {
            for (gw, gh) in [(32, 16), (36, 20)] {
                let hdr = crate::ultrahdr::tests::with_gain(&crate::ultrahdr::tests::sample(w, h), &jpeg_of(gw, gh, turbojpeg::Subsamp::Sub2x2, false));
                for turn in turns {
                    let (_, lossy) = crate::ultrahdr::turned(&hdr, turn, None).unwrap().unwrap();
                    assert_eq!(super::turn_decodes(&hdr, "a.jpg", turn), lossy, "Ultra HDR {w}x{h}, gain map {gw}x{gh} {turn:?}");
                }
            }
        }
        let png = {
            let mut v = Vec::new();
            DynamicImage::new_rgb8(8, 8).write_to(&mut Cursor::new(&mut v), image::ImageFormat::Png).unwrap();
            v
        };
        assert!(super::turn_decodes(&png, "a.png", t.then(Op::Cw)));
    }

    /// Save and Convert ask for the memory of a turn only when it decodes, and of a JPEG only from
    /// all of it: a JPEG turned without re-encoding never; one that is encoded again, a PNG,
    /// when over half the RAM.
    #[test]
    fn turn_too_large_only_when_decoded() {
        use crate::transform::{Op, Turn};
        let cw = Turn::default().then(Op::Cw);
        let (fits, not) = (jpeg_of(32, 32, turbojpeg::Subsamp::Sub2x2, false), jpeg_of(32, 40, turbojpeg::Subsamp::Sub2x2, false));
        let len = |b: &[u8]| b.len() as u64;
        let need = |b: &[u8], name| crate::view_memory::estimate(b, len(b), name, crate::view_memory::Use::Whole).need;
        assert_eq!(super::turn_too_large(&fits, len(&fits), "a.jpg", cw, 0), None, "without decoding");
        assert_eq!(super::turn_too_large(&not, len(&not), "a.jpg", cw, 0), Some(need(&not, "a.jpg")));
        assert_eq!(super::turn_too_large(&not, len(&not), "a.jpg", cw, 1 << 40), None, "room enough");
        assert_eq!(super::turn_too_large(&not, len(&not) + 1, "a.jpg", cw, 0), None, "only its start");
        // An Ultra HDR photo: its gain map is decoded too.
        let hdr = crate::ultrahdr::tests::sample(68, 44);
        let gain = crate::ultrahdr::split(&hdr).unwrap().1;
        assert_eq!(super::turn_too_large(&hdr, len(&hdr), "a.jpg", cw, 0), Some(need(&hdr, "a.jpg") + need(gain, "a.jpg")));
        // Only what is decoded is counted: the gain map alone (R37.1), or the photo alone.
        let with = |w, h, gain: &[u8]| crate::ultrahdr::tests::with_gain(&crate::ultrahdr::tests::sample(w, h), gain);
        let alone = with(64, 48, &not);
        assert_eq!(super::turn_too_large(&alone, len(&alone), "a.jpg", cw, 0), Some(need(&not, "a.jpg")), "the gain map alone");
        let photo = with(68, 44, &fits);
        assert_eq!(super::turn_too_large(&photo, len(&photo), "a.jpg", cw, 0), Some(need(&photo, "a.jpg")), "the photo alone");
        let mut png = Vec::new();
        DynamicImage::new_rgb8(30, 20).write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        assert_eq!(super::turn_too_large(&png, len(&png), "a.png", cw, 0), Some(need(&png, "a.png")));
    }

    /// Reading again after the audit 0.80.0, E.60: a photo opened to be edited is counted with its gain
    /// map, here larger than the photo, that the save decodes; only one that has it.
    #[test]
    fn edit_too_large_with_the_gain_map() {
        let need = |b: &[u8]| crate::view_memory::estimate(b, b.len() as u64, "a.jpg", crate::view_memory::Use::Whole).need;
        let gain = jpeg_of(640, 480, turbojpeg::Subsamp::Sub2x2, false);
        let hdr = crate::ultrahdr::tests::with_gain(&crate::ultrahdr::tests::sample(64, 48), &gain);
        let both = need(&hdr) + need(&gain);
        assert_eq!(super::edit_too_large(&hdr, 2 * both - 2), Some(both));
        assert_eq!(super::edit_too_large(&hdr, 2 * both), None, "exactly half");
        assert_eq!(super::edit_too_large(&gain, 0), None, "without a gain map: asked when it is read");
    }

    /// Audit 3.4: the check made at every opening ("can this file be turned in place?") decodes
    /// the first frames of a GIF: one whose screen is 65535 x 65535 is answered "no" without
    /// asking for its 17 GB.
    #[test]
    fn audit_3_4_gif_turn_check() {
        let mut bytes = Vec::new();
        {
            let frame = || image::Frame::new(image::RgbaImage::from_pixel(8, 6, image::Rgba([255, 0, 0, 255])));
            image::codecs::gif::GifEncoder::new(&mut bytes).encode_frames(vec![frame(), frame()]).unwrap();
        }
        bytes[6..10].copy_from_slice(&[0xFF; 4]);
        assert!(!can_turn_in_place(&bytes, "a.gif"));
    }

    /// A JPEG written by hand: SOI, `before`, an APP0 of two bytes, a scan header, coded data
    /// with a stuffed 0xFF00 and a restart marker, `inside` (still in the coded data), EOI.
    fn by_hand(before: &[u8], inside: &[u8]) -> Vec<u8> {
        let coded = [1, 0xFF, 0, 2, 0xFF, 0xD0, 3];
        [&[0xFF, 0xD8][..], before, &[0xFF, 0xE0, 0, 4, 1, 2, 0xFF, 0xDA, 0, 2], &coded, inside, &[0xFF, 0xD9]].concat()
    }

    /// What `jpeg_end` gives on cut and odd files (audit 3.17; it is not one of the readers made
    /// to use `jpeg_segments::segments`, which stops at the scan): unlike that one, it passes over fill
    /// bytes (0xFF before a marker) and markers without a length (TEM, restarts), and an EOI
    /// before the scan is the end.
    #[test]
    fn jpeg_end_of_cut_and_odd_files() {
        use super::jpeg_end;
        let plain = by_hand(&[], &[]);
        assert_eq!(jpeg_end(&plain), Some((plain.len(), false)));
        assert_eq!(jpeg_end(&[&plain[..], &[0, 0, 7]].concat()), Some((plain.len(), false)), "bytes after EOI");
        // Fill bytes before a marker, at the start and in the coded data; markers without a length.
        for (before, inside) in [(&[0xFF][..], &[][..]), (&[], &[0xFF]), (&[0xFF, 0x01], &[]), (&[0xFF, 0xD3], &[])] {
            let b = by_hand(before, inside);
            assert_eq!(jpeg_end(&b), Some((b.len(), false)), "{before:?} {inside:?}");
        }
        // An MPF segment.
        let mpf = by_hand(&[0xFF, 0xE2, 0, 6, b'M', b'P', b'F', 0], &[]);
        assert_eq!(jpeg_end(&mpf), Some((mpf.len(), true)));
        // An EOI before the scan.
        assert_eq!(jpeg_end(&[0xFF, 0xD8, 0xFF, 0xD9, 9, 9]), Some((4, false)));
        // Lengths 0 and 1, a byte that is not 0xFF where a marker should be, no SOI.
        for before in [&[0xFF, 0xFE, 0, 0][..], &[0xFF, 0xFE, 0, 1], &[0]] {
            assert_eq!(jpeg_end(&by_hand(before, &[])), None, "{before:?}");
        }
        assert_eq!(jpeg_end(&[&[0, 0][..], &plain[2..]].concat()), None);
        // Cut anywhere before the end of EOI: in a marker, in a length, in a segment, in the
        // coded data.
        for n in 0..plain.len() {
            assert_eq!(jpeg_end(&plain[..n]), None, "cut at {n}");
        }
        // A segment longer than the file.
        assert_eq!(jpeg_end(&[0xFF, 0xD8, 0xFF, 0xE1, 0, 99, 1, 2]), None);
    }
}
