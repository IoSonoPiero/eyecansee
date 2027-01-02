//! Flips and quarter turns (Image > Transform), as GIMP has them. Any mix of them is one of the 8
//! orientations of a rectangle, kept as a horizontal flip done first and then clockwise quarter
//! turns: the viewer draws it by moving the texture corners, saving turns the pixels once.
//! A JPEG is turned without re-encoding (libjpeg-turbo, as jpegtran) when its size allows it.

use eframe::egui;
use image::DynamicImage;
use image::metadata::Orientation;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Turn {
    flip: bool,
    /// Clockwise quarter turns, 0 to 3.
    quarter: u8,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Op {
    FlipH,
    FlipV,
    Cw,
    Ccw,
    Half,
}

impl Turn {
    pub fn is_none(self) -> bool {
        self == Turn::default()
    }

    /// Upside down: half a turn, or flipped top to bottom (a horizontal flip and half a turn).
    /// The Photo Sphere tags of a panorama (#188) are then no longer true: its sky is below.
    pub fn upside_down(self) -> bool {
        self.quarter == 2
    }

    /// The quarter turns alone: what a video shows and saves (it cannot be flipped without
    /// encoding it again).
    pub fn turns_only(self) -> Turn {
        Turn { flip: false, quarter: self.quarter }
    }

    /// The same as FFmpeg filters, in order (the flip first, as `apply`).
    pub fn video_filters(self) -> Vec<&'static str> {
        let mut f = if self.flip { vec!["hflip"] } else { Vec::new() };
        match self.quarter {
            1 => f.push("transpose=clock"),
            2 => f.extend(["hflip", "vflip"]),
            3 => f.push("transpose=cclock"),
            _ => {}
        }
        f
    }

    /// The horizontal flip done first, and the clockwise quarter turns after it (0 to 3).
    pub fn parts(self) -> (bool, u8) {
        (self.flip, self.quarter)
    }

    /// Width and height swap.
    pub fn sideways(self) -> bool {
        self.quarter % 2 == 1
    }

    /// `op` done after this.
    pub fn then(self, op: Op) -> Turn {
        let q = self.quarter;
        match op {
            Op::Cw => Turn { flip: self.flip, quarter: (q + 1) % 4 },
            Op::Ccw => Turn { flip: self.flip, quarter: (q + 3) % 4 },
            Op::Half => Turn { flip: self.flip, quarter: (q + 2) % 4 },
            // F·R^q = R^-q·F; a vertical flip is a horizontal one and half a turn.
            Op::FlipH => Turn { flip: !self.flip, quarter: (4 - q) % 4 },
            Op::FlipV => Turn { flip: !self.flip, quarter: (6 - q) % 4 },
        }
    }

    /// This done after `first`.
    pub fn after(self, first: Turn) -> Turn {
        let mut t = first;
        if self.flip {
            t = t.then(Op::FlipH);
        }
        for _ in 0..self.quarter {
            t = t.then(Op::Cw);
        }
        t
    }

    /// What an EXIF orientation does to make the image upright.
    pub fn from_orientation(o: Orientation) -> Turn {
        let (flip, quarter) = match o {
            Orientation::NoTransforms => (false, 0),
            Orientation::Rotate90 => (false, 1),
            Orientation::Rotate180 => (false, 2),
            Orientation::Rotate270 => (false, 3),
            Orientation::FlipHorizontal => (true, 0),
            Orientation::FlipVertical => (true, 2),
            // Turned first, then flipped: the same as flipped first and turned the other way.
            Orientation::Rotate90FlipH => (true, 3),
            Orientation::Rotate270FlipH => (true, 1),
        };
        Turn { flip, quarter }
    }

    /// The EXIF orientation (1 to 8) that asks for this turn: `from_orientation` back.
    pub fn orientation(self) -> u8 {
        (1..=8).find(|o| Orientation::from_exif(*o).map(Turn::from_orientation) == Some(self)).unwrap_or(1)
    }

    /// `img` turned, made from it without a copy of it first (audit 3.11); `None`: no turn.
    pub fn turned(self, img: &DynamicImage) -> Option<DynamicImage> {
        let flipped = self.flip.then(|| img.fliph());
        let from = flipped.as_ref().unwrap_or(img);
        Some(match self.quarter {
            1 => from.rotate90(),
            2 => from.rotate180(),
            3 => from.rotate270(),
            _ => return flipped,
        })
    }

    pub fn apply(self, img: &mut DynamicImage) {
        if self.flip {
            *img = img.fliph();
        }
        *img = match self.quarter {
            1 => img.rotate90(),
            2 => img.rotate180(),
            3 => img.rotate270(),
            _ => return,
        };
    }

    /// Point of the texture (0 to 1 on each side) shown at `shown` once turned.
    pub fn source_uv(self, shown: egui::Pos2) -> egui::Pos2 {
        let mut p = shown;
        for _ in 0..self.quarter {
            p = egui::pos2(p.y, 1.0 - p.x);
        }
        if self.flip { egui::pos2(1.0 - p.x, p.y) } else { p }
    }

    fn jpeg_op(self) -> turbojpeg::TransformOp {
        use turbojpeg::TransformOp::*;
        match (self.flip, self.quarter) {
            (false, 0) => None,
            (false, 1) => Rot90,
            (false, 2) => Rot180,
            (false, 3) => Rot270,
            (true, 0) => Hflip,
            (true, 2) => Vflip,
            (true, 1) => Transverse,
            _ => Transpose,
        }
    }
}

/// The JPEG turned without decoding it, upright (its EXIF orientation is done too and set back to
/// "upright"). `None` when the size is not a multiple of the blocks: the edge could not be kept.
pub fn jpeg_lossless(bytes: &[u8], turn: Turn) -> Option<Vec<u8>> {
    // Upside down as shown (after its EXIF orientation): what the Photo Sphere tags describe.
    jpeg_lossless_with(bytes, turn.after(exif_turn(bytes)), turn.upside_down())
}

/// Whether `jpeg_lossless_total` turns the JPEG `bytes` by `total` without decoding it, from its
/// header: not a lossless JPEG, and the sides the turn moves are made of whole blocks (the check
/// of libjpeg-turbo's `perfect` transform, `jtransform_perfect_transform`). An unknown
/// subsampling: not known, so no.
pub fn jpeg_lossless_fits(bytes: &[u8], total: Turn) -> bool {
    use turbojpeg::TransformOp::*;
    let Ok(h) = turbojpeg::read_header(bytes) else { return false };
    if h.is_lossless || h.subsamp == turbojpeg::Subsamp::Unknown {
        return false;
    }
    let (across, down) = (h.width % h.subsamp.mcu_width() == 0, h.height % h.subsamp.mcu_height() == 0);
    match total.jpeg_op() {
        None | Transpose => true,
        Hflip | Rot270 => across,
        Vflip | Rot90 => down,
        // Rot180, Transverse, and any other.
        _ => across && down,
    }
}

/// The turn the EXIF orientation of a JPEG asks for (none without EXIF).
pub fn exif_turn(bytes: &[u8]) -> Turn {
    use image::ImageDecoder;
    let exif = image::codecs::jpeg::JpegDecoder::new(std::io::Cursor::new(bytes))
        .ok()
        .and_then(|mut d| d.orientation().ok())
        .unwrap_or(Orientation::NoTransforms);
    Turn::from_orientation(exif)
}

/// As `jpeg_lossless`, with the whole turn given: its own EXIF orientation is not looked at
/// (the gain map of an Ultra HDR photo turns as the photo does). The segments libjpeg-turbo
/// copies are made to fit: EXIF, XMP, Photoshop block (`meta_write::fit_jpeg_segments`).
pub fn jpeg_lossless_total(bytes: &[u8], total: Turn) -> Option<Vec<u8>> {
    jpeg_lossless_with(bytes, total, false)
}

/// Whether the JPEG `bytes` is one EyeCanSee opens (`pixel_limit`).
fn within_limit(bytes: &[u8]) -> bool {
    turbojpeg::read_header(bytes).is_ok_and(|h| crate::pixel_limit::check(h.width as u64, h.height as u64).is_ok())
}

/// As `jpeg_lossless_total`; `upside`: the picture as shown ends upside down, and its Photo Sphere
/// tags go (#188).
fn jpeg_lossless_with(bytes: &[u8], total: Turn, upside: bool) -> Option<Vec<u8>> {
    // libjpeg-turbo would ask for the memory of the declared size: decoded instead, it is refused.
    if !within_limit(bytes) {
        return None;
    }
    let mut t = turbojpeg::Transform::op(total.jpeg_op());
    t.perfect = true;
    let mut out = turbojpeg::transform(&t, bytes).ok()?.to_vec();
    let h = turbojpeg::read_header(&out).ok()?;
    upright_exif(&mut out, h.width as u32, h.height as u32);
    if total.sideways() {
        exchange_density(&mut out);
    }
    Some(crate::meta_write::fit_jpeg_segments(&out, h.width as u32, h.height as u32, upside))
}

/// Sets the orientation in the EXIF segment of a JPEG to "upright", in place, and makes the rest
/// fit the `w` × `h` pixels (`meta::fit_exif`): the segments are copied as they were.
fn upright_exif(jpeg: &mut [u8], w: u32, h: u32) {
    let exif = crate::jpeg_segments::segments(jpeg).into_iter().find(|&(m, s, e)| m == 0xE1 && jpeg[s + 4..e].starts_with(b"Exif\0\0"));
    if let Some((_, s, e)) = exif {
        let tiff = &mut jpeg[s + 10..e];
        let _ = Orientation::remove_from_exif_chunk(tiff);
        crate::meta::fit_exif(tiff, w, h);
    }
}

/// The density across and the one down of a JPEG exchanged, where its JFIF header and its EXIF say them: a fax turned a
/// quarter (RILDUB R34.2). In place: nothing else moves.
// ponytail: not in a Photoshop block, which is read only when neither of the two is there.
fn exchange_density(jpeg: &mut [u8]) {
    for (marker, s, e) in crate::jpeg_segments::segments(jpeg) {
        let Some(own) = jpeg.get_mut(s + 4..e) else { continue };
        if marker == 0xE0 && own.starts_with(b"JFIF\0") && own.len() >= 12 {
            let (x, y) = own[8..12].split_at_mut(2);
            x.swap_with_slice(y);
        } else if marker == 0xE1 && own.starts_with(b"Exif\0\0") {
            let tiff = &mut own[6..];
            let Some(little) = crate::binary::tiff_order(tiff) else { continue };
            let Some(main) = crate::binary::u32_at(tiff, 4, little).map(|at| at as usize) else { continue };
            let n = crate::binary::u16_at(tiff, main, little).unwrap_or(0) as usize;
            let of = |tag| (0..n).map(|k| main + 2 + 12 * k).find(|&at| at + 12 <= tiff.len() && crate::binary::u16_at(tiff, at, little) == Some(tag));
            if let (Some(x), Some(y)) = (of(282), of(283)) {
                // Type, count and value, or its place.
                (2..12).for_each(|i| tiff.swap(x + i, y + i));
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use image::{GenericImageView, Rgb, RgbImage};

    const OPS: [Op; 5] = [Op::FlipH, Op::FlipV, Op::Cw, Op::Ccw, Op::Half];

    fn sample() -> DynamicImage {
        DynamicImage::ImageRgb8(RgbImage::from_fn(3, 2, |x, y| Rgb([x as u8 * 80, y as u8 * 200, 7])))
    }

    fn by_hand(img: &DynamicImage, op: Op) -> DynamicImage {
        match op {
            Op::FlipH => img.fliph(),
            Op::FlipV => img.flipv(),
            Op::Cw => img.rotate90(),
            Op::Ccw => img.rotate270(),
            Op::Half => img.rotate180(),
        }
    }

    /// Every pair of operations gives the same pixels as doing them one after the other, and the
    /// viewer's corners agree with the pixels.
    #[test]
    fn compose() {
        for a in OPS {
            for b in OPS {
                let turn = Turn::default().then(a).then(b);
                let mut img = sample();
                turn.apply(&mut img);
                let expected = by_hand(&by_hand(&sample(), a), b);
                assert_eq!(img.to_rgb8(), expected.to_rgb8(), "{a:?} {b:?}");
                let (w, h) = expected.dimensions();
                for (x, y) in [(0, 0), (w - 1, 0), (0, h - 1), (w - 1, h - 1)] {
                    let shown = egui::pos2((x as f32 + 0.5) / w as f32, (y as f32 + 0.5) / h as f32);
                    let s = turn.source_uv(shown);
                    let src = sample().get_pixel((s.x * 3.0) as u32, (s.y * 2.0) as u32);
                    assert_eq!(src, expected.get_pixel(x, y), "{a:?} {b:?} corner {x},{y}");
                }
            }
        }
    }

    /// Lossless JPEG turn of a 32×16 image with EXIF orientation 6: same as decoding and turning.
    #[test]
    fn jpeg_turn() {
        let img = DynamicImage::ImageRgb8(RgbImage::from_fn(32, 16, |x, y| Rgb([(x * 8) as u8, (y * 16) as u8, 128])));
        let mut jpeg = Vec::new();
        img.write_to(&mut std::io::Cursor::new(&mut jpeg), image::ImageFormat::Jpeg).unwrap();
        // EXIF with orientation 6 (turn clockwise), inserted after SOI.
        let tiff: [u8; 26] = [b'I', b'I', 42, 0, 8, 0, 0, 0, 1, 0, 0x12, 0x01, 3, 0, 1, 0, 0, 0, 6, 0, 0, 0, 0, 0, 0, 0];
        let mut app1 = vec![0xFF, 0xE1];
        app1.extend_from_slice(&((2 + 6 + tiff.len()) as u16).to_be_bytes());
        app1.extend_from_slice(b"Exif\0\0");
        app1.extend_from_slice(&tiff);
        jpeg.splice(2..2, app1);
        let shown = crate::decode::decode_full(&jpeg, "x.jpg").unwrap();
        assert_eq!(shown.dimensions(), (16, 32));

        let turn = Turn::default().then(Op::Cw).then(Op::FlipH);
        let out = jpeg_lossless(&jpeg, turn).unwrap();
        assert!(!crate::save_back::turned_file(&jpeg, "x.jpg", turn).unwrap().1, "turned without loss");
        let got = crate::decode::decode_full(&out, "x.jpg").unwrap().to_rgb8();
        let mut expected = shown;
        turn.apply(&mut expected);
        assert_eq!(got.dimensions(), expected.dimensions());
        let diff = got.pixels().zip(expected.to_rgb8().pixels()).map(|(a, b)| (a[0] as i32 - b[0] as i32).abs().max((a[1] as i32 - b[1] as i32).abs())).max().unwrap();
        assert!(diff <= 3, "{diff}");
    }

    /// `jpeg` with `w` × `h` in its header, whatever it holds: a file made up for a limit.
    pub(crate) fn declared(jpeg: &[u8], w: u16, h: u16) -> Vec<u8> {
        let mut out = jpeg.to_vec();
        let (_, at, _) = crate::jpeg_segments::segments(jpeg).into_iter().find(|s| matches!(s.0, 0xC0 | 0xC2)).unwrap();
        out[at + 5..at + 9].copy_from_slice(&[h.to_be_bytes(), w.to_be_bytes()].concat());
        out
    }

    /// A JPEG that declares more pixels than EyeCanSee opens is not given to libjpeg-turbo to turn,
    /// which would ask for its memory: neither a photo nor a gain map.
    #[test]
    fn a_huge_jpeg_is_not_turned() {
        let mut jpeg = Vec::new();
        DynamicImage::new_rgb8(16, 16).write_to(&mut std::io::Cursor::new(&mut jpeg), image::ImageFormat::Jpeg).unwrap();
        assert!(within_limit(&jpeg) && within_limit(&declared(&jpeg, 32768, 16384)));
        let huge = declared(&jpeg, 60000, 60000);
        assert!(!within_limit(&huge));
        assert!(jpeg_lossless(&huge, Turn::default().then(Op::Cw)).is_none());
        assert!(jpeg_lossless_total(&huge, Turn::default().then(Op::Cw)).is_none());
    }

    /// Sizes the blocks do not divide: the JPEG is encoded again, still turned; a PNG too.
    #[test]
    fn saved_file() {
        let img = DynamicImage::ImageRgb8(RgbImage::from_fn(30, 17, |x, _| Rgb([(x * 8) as u8, 0, 0])));
        for name in ["x.jpg", "x.png"] {
            let mut file = Vec::new();
            let format = if name.ends_with("jpg") { image::ImageFormat::Jpeg } else { image::ImageFormat::Png };
            img.write_to(&mut std::io::Cursor::new(&mut file), format).unwrap();
            if name.ends_with("jpg") {
                assert!(jpeg_lossless(&file, Turn::default().then(Op::Cw)).is_none());
            }
            let (out, lossy) = crate::save_back::turned_file(&file, name, Turn::default().then(Op::Cw)).unwrap();
            // Encoded again: with loss for the JPEG, not for the PNG (the confirmation says so).
            assert_eq!(lossy, name.ends_with("jpg"), "{name}");
            let back = crate::decode::decode_full(&out, name).unwrap();
            assert_eq!(back.dimensions(), (17, 30), "{name}");
            // The left edge (dark) is now at the top.
            assert!(back.get_pixel(8, 0)[0] < 40 && back.get_pixel(8, 29)[0] > 180, "{name}");
        }
        assert!(crate::save_back::turned_file(b"", "x.gif", Turn::default()).is_err());
    }

    /// An APP1 EXIF segment whose only tag is the orientation, 6 (turn a quarter clockwise).
    const EXIF6: [u8; 36] = [
        0xFF, 0xE1, 0, 34, b'E', b'x', b'i', b'f', 0, 0, b'I', b'I', 42, 0, 8, 0, 0, 0, 1, 0, 0x12, 0x01, 3, 0, 1, 0, 0, 0, 6, 0, 0, 0, 0, 0, 0, 0,
    ];

    /// Where the orientation's value is in `EXIF6`.
    const VALUE: usize = 28;

    /// `jpeg` after `upright_exif`, with the place of the orientation it set to 1 (upright), if
    /// any.
    fn upright(jpeg: &[u8]) -> (Vec<u8>, Option<usize>) {
        let mut out = jpeg.to_vec();
        upright_exif(&mut out, 16, 16);
        let changed: Vec<usize> = (0..jpeg.len()).filter(|&i| out[i] != jpeg[i]).collect();
        match changed.as_slice() {
            [] => (out, None),
            [at] if jpeg[*at] == 6 && out[*at] == 1 => (out, Some(*at)),
            _ => panic!("other bytes changed: {changed:?}"),
        }
    }

    /// What `upright_exif` does on cut and odd files, fixed before it was made to use
    /// `jpeg_segments::segments` (audit 3.17): the first EXIF segment before the scan is set upright,
    /// anything cut or out of place before it leaves the file as it was. Every marker is read as
    /// one with a length: a restart marker or an EOI followed by two bytes that fit is passed
    /// over as a segment. A fill byte (0xFF before a marker) is passed over since Q31.
    #[test]
    fn upright_exif_of_cut_and_odd_files() {
        let soi = [0xFF, 0xD8];
        let xmp = [&[0xFF, 0xE1, 0, 11][..], b"http://ns"].concat();
        let file = |before: &[u8]| [&soi[..], before, &EXIF6, &[0xFF, 0xDA, 0, 2]].concat();
        // First, after an XMP, after empty segments and markers read with a length.
        for before in [&[][..], &xmp, &[0xFF, 0xFE, 0, 2], &[0xFF, 0xD0, 0, 2], &[0xFF, 0xD9, 0, 2], &[0xFF]] {
            assert_eq!(upright(&file(before)).1, Some(2 + before.len() + VALUE), "{before:?}");
        }
        // Only the first of two.
        let two = [&soi[..], &EXIF6, &EXIF6].concat();
        assert_eq!(upright(&two).1, Some(2 + VALUE));
        // After the scan, a byte that is not 0xFF: nothing changes.
        for before in [&[0xFF, 0xDA, 0, 2][..], &[0]] {
            assert_eq!(upright(&file(before)).1, None, "{before:?}");
        }
        // The EXIF segment cut, or the file cut in its marker or length.
        let whole = [&soi[..], &EXIF6].concat();
        for n in [0, 1, 2, 3, 4, 5, 30, 37] {
            assert_eq!(upright(&whole[..n]).1, None, "cut at {n}");
        }
        assert_eq!(upright(&whole).1, Some(2 + VALUE));
        // No SOI: not looked at.
        assert_eq!(upright(&[&[0, 0][..], &EXIF6].concat()).1, Some(2 + VALUE));
    }

    /// A segment of length 0 or 1 before the EXIF ends the walk, as in `jpeg_segments::segments`
    /// (audit 3.3): the content of a segment starts after its length, and it panicked here. Its
    /// only files are libjpeg-turbo's, which never writes one.
    #[test]
    fn upright_exif_after_a_length_below_two() {
        for len in [0, 1] {
            let file = [&[0xFF, 0xD8, 0xFF, 0xFE, 0, len][..], &EXIF6].concat();
            assert_eq!(upright(&file).1, None, "{len}");
        }
    }
}
