//! The quality a JPEG was saved at, read back from its quantization tables, and its colour
//! subsampling: a JPEG saved again as JPEG by the editor or the viewer keeps both, so it is not
//! compressed harder a second time. The tables are compared with the standard
//! IJG ones scaled for each quality from 1 to 100 (what libjpeg, libjpeg-turbo and most cameras
//! and programs write), as ImageMagick estimates it; with other tables the nearest wins.

use super::{Chroma, Options};

/// The quality when it cannot be read (no table, a broken file).
pub const FALLBACK: u8 = 92;

/// The IJG tables of quality 50, luminance and chrominance, in natural (row) order.
const LUMA: [u16; 64] = [
    16, 11, 10, 16, 24, 40, 51, 61, 12, 12, 14, 19, 26, 58, 60, 55, 14, 13, 16, 24, 40, 57, 69, 56, 14, 17, 22, 29, 51, 87, 80, 62, 18, 22, 37, 56, 68, 109, 103, 77, 24, 35, 55, 64, 81, 104, 113, 92, 49, 64, 78, 87, 103, 121, 120,
    101, 72, 92, 95, 98, 112, 100, 103, 99,
];
const CHROMA: [u16; 64] = [
    17, 18, 24, 47, 99, 99, 99, 99, 18, 21, 26, 66, 99, 99, 99, 99, 24, 26, 56, 99, 99, 99, 99, 99, 47, 66, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
    99, 99, 99, 99, 99, 99, 99, 99,
];

/// Where each value of a table stored in the file (zigzag order) goes in natural order.
const ZIGZAG: [usize; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59, 52, 45, 38, 31, 39, 46, 53, 60,
    61, 54, 47, 55, 62, 63,
];

/// A standard table scaled for `q` as libjpeg does (`jpeg_quality_scaling`, baseline values).
fn scaled(table: &[u16; 64], q: u32) -> [u16; 64] {
    let scale = if q < 50 { 5000 / q } else { 200 - 2 * q };
    table.map(|v| ((v as u32 * scale + 50) / 100).clamp(1, 255) as u16)
}

/// The quantization tables (by id, natural order) and the sampling (horizontal, vertical) of the
/// components of a JPEG, read up to its first frame header.
type Read = (Vec<(u8, [u16; 64])>, Vec<(u8, u8)>);

fn read(bytes: &[u8]) -> Option<Read> {
    if bytes.get(..2)? != [0xFF, 0xD8] {
        return None;
    }
    let (mut tables, mut sampling) = (Vec::new(), Vec::new());
    // The list stops before the scan, at a byte out of place or a segment cut: no frame header.
    for (marker, start, end) in crate::jpeg_segments::segments(bytes) {
        let body = &bytes[start + 4..end];
        match marker {
            0xDB => {
                let mut p = 0;
                while p < body.len() {
                    let (precision, id) = (body[p] >> 4, body[p] & 15);
                    let size = if precision == 0 { 1 } else { 2 };
                    let values = body.get(p + 1..p + 1 + 64 * size)?;
                    let mut table = [0u16; 64];
                    for (i, &to) in ZIGZAG.iter().enumerate() {
                        table[to] = if size == 1 { values[i] as u16 } else { u16::from_be_bytes([values[2 * i], values[2 * i + 1]]) };
                    }
                    tables.push((id, table));
                    p += 1 + 64 * size;
                }
            }
            // The frame header: the components' sampling, then the tables are all read.
            0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF => {
                let n = *body.get(5)? as usize;
                for c in 0..n {
                    let s = *body.get(6 + 3 * c + 1)?;
                    sampling.push((s >> 4, s & 15));
                }
                return Some((tables, sampling));
            }
            // An EOI before the frame header: none, whatever `segments` reads after it.
            0xD9 => return None,
            _ => {}
        }
    }
    None
}

/// The quality (1-100) whose standard tables are nearest to the file's, and its colour
/// subsampling; `None` when the file has no table to read.
pub fn of(bytes: &[u8]) -> Option<(u8, Chroma)> {
    let (tables, sampling) = read(bytes)?;
    let luma = tables.iter().find(|(id, _)| *id == 0).or(tables.first())?.1;
    let chroma = tables.iter().find(|(id, _)| *id == 1).map(|t| t.1);
    let distance = |q: u32| {
        let d = |a: &[u16; 64], b: &[u16; 64]| a.iter().zip(b).map(|(x, y)| (*x as i64 - *y as i64).abs()).sum::<i64>();
        d(&luma, &scaled(&LUMA, q)) + chroma.map_or(0, |c| d(&c, &scaled(&CHROMA, q)))
    };
    let q = (1..=100).min_by_key(|&q| distance(q))? as u8;
    let chroma = match sampling.as_slice() {
        [_] => Chroma::Grey,
        [(h, v), rest @ ..] if rest.iter().all(|s| *s == (1, 1)) => match (h, v) {
            (1, 1) => Chroma::Full,
            (2, 1) => Chroma::Half,
            _ => Chroma::Quarter,
        },
        _ => Chroma::Quarter,
    };
    Some((q, chroma))
}

/// The options to write a JPEG again as `original` was: its quality and subsampling, or quality
/// `FALLBACK` (and 4:2:0) when they cannot be read.
pub fn like(original: &[u8], o: Options) -> Options {
    let (jpeg_quality, chroma) = of(original).unwrap_or((FALLBACK, Chroma::Quarter));
    Options { jpeg_quality, chroma, ..o }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::encode::{Format, Original};

    /// A JPEG of a gradient saved by libjpeg-turbo (as EyeCanSee writes them) at `q` with `chroma`.
    pub(crate) fn jpeg(q: u8, chroma: Chroma) -> Vec<u8> {
        let img = image::DynamicImage::ImageRgb8(image::RgbImage::from_fn(64, 48, |x, y| image::Rgb([(x * 4) as u8, (y * 5) as u8, 90])));
        Original::with_meta(img, &[]).encode(&Options { format: Format::Jpeg, jpeg_quality: q, chroma, ..Options::default() }).unwrap()
    }

    /// The quality and subsampling come back as saved, for every quality and the usual samplings.
    #[test]
    fn read_back() {
        for q in [1, 10, 49, 50, 51, 75, 80, 90, 92, 95, 99, 100] {
            assert_eq!(of(&jpeg(q, Chroma::Quarter)), Some((q, Chroma::Quarter)), "{q}");
        }
        assert_eq!(of(&jpeg(95, Chroma::Full)), Some((95, Chroma::Full)));
        assert_eq!(of(&jpeg(70, Chroma::Half)), Some((70, Chroma::Half)));
        assert_eq!(of(&jpeg(85, Chroma::Grey)), Some((85, Chroma::Grey)));
    }

    /// An original with fill bytes before its segments: its quality is proposed as well (Q31).
    #[test]
    fn read_after_fill_bytes() {
        assert_eq!(of(&crate::ultrahdr::tests::with_fill(&jpeg(92, Chroma::Full))), Some((92, Chroma::Full)));
    }

    /// Tables that are not the standard ones (here those of 80 with some values changed by
    /// a few): the nearest quality.
    #[test]
    fn nearest_for_other_tables() {
        let mut bytes = jpeg(80, Chroma::Quarter);
        let dqt = bytes.windows(2).position(|w| w == [0xFF, 0xDB]).unwrap();
        for i in [10, 20, 30, 40, 50, 60] {
            bytes[dqt + 5 + i] = bytes[dqt + 5 + i].saturating_add(3);
        }
        let (q, _) = of(&bytes).unwrap();
        assert!((78..=80).contains(&q), "{q}");
    }

    /// The viewer's Save, when it must encode again (a turn the JPEG's size does not allow
    /// without loss), keeps the quality too.
    #[test]
    fn viewer_save_keeps_it() {
        let img = image::DynamicImage::ImageRgb8(image::RgbImage::from_fn(61, 45, |x, y| image::Rgb([(x * 4) as u8, (y * 5) as u8, 90])));
        let bytes = Original::with_meta(img, &[]).encode(&Options { format: Format::Jpeg, jpeg_quality: 75, chroma: Chroma::Half, ..Options::default() }).unwrap();
        let (out, lossy) = crate::save_back::edited_file(&bytes, "a.jpg", |i| *i = i.rotate90()).unwrap();
        assert!(lossy);
        assert_eq!(of(&out), Some((75, Chroma::Half)));
    }

    /// Nothing to read (not a JPEG, cut before its tables): the options at 92 and 4:2:0.
    #[test]
    fn fallback() {
        assert_eq!(of(b"not a jpeg"), None);
        let cut = &jpeg(80, Chroma::Full)[..20];
        assert_eq!(of(cut), None);
        let o = like(cut, Options::default());
        assert_eq!((o.jpeg_quality, o.chroma), (92, Chroma::Quarter));
    }

    /// A JPEG written by hand: SOI, `before`, a table of sevens (id 0), a frame header of three
    /// components sampled 2×2, 1×1 and 1×1, then `after`.
    fn by_hand(before: &[u8], after: &[u8]) -> Vec<u8> {
        let dqt = [&[0xFF, 0xDB, 0, 67, 0][..], &[7; 64]].concat();
        let sof = [0xFF, 0xC0, 0, 17, 8, 0, 16, 0, 16, 3, 1, 0x22, 0, 2, 0x11, 1, 3, 0x11, 1];
        [&[0xFF, 0xD8][..], before, &dqt, &sof, after].concat()
    }

    /// What `read` gives on cut and odd files, fixed before it was made to use
    /// `jpeg_segments::segments` (audit 3.17): the tables and the sampling only when the frame header
    /// is reached, `None` for anything cut or out of place before it. Every marker is read as one
    /// with a length: a restart marker followed by two bytes that fit is passed over as a segment;
    /// an EOI before the frame header gives `None` even when a good table and frame header follow
    /// it. A fill byte (0xFF before a marker) is passed over since Q31.
    #[test]
    fn read_of_cut_and_odd_files() {
        let good = Some((vec![(0, [7; 64])], vec![(2, 2), (1, 1), (1, 1)]));
        let sos = [0xFF, 0xDA, 0, 2];
        assert_eq!(read(&by_hand(&[], &sos)), good);
        // An empty comment, a restart marker with a length, a fill byte, anything cut after the
        // frame header.
        for before in [&[0xFF, 0xFE, 0, 2][..], &[0xFF, 0xD0, 0, 2], &[0xFF]] {
            assert_eq!(read(&by_hand(before, &sos)), good, "{before:?}");
        }
        assert_eq!(read(&by_hand(&[], &[0xFF, 0xE1, 0, 99])), good);
        assert_eq!(read(&by_hand(&[], &[0])), good);
        // A byte that is not 0xFF, lengths 0 and 1, a scan or an EOI before the table.
        for before in [&[0][..], &[0xFF, 0xFE, 0, 0], &[0xFF, 0xFE, 0, 1], &[0xFF, 0xDA, 0, 2], &[0xFF, 0xD9, 0, 2]] {
            assert_eq!(read(&by_hand(before, &sos)), None, "{before:?}");
        }
        // No SOI.
        let whole = by_hand(&[], &sos);
        assert_eq!(read(&[&[0, 0][..], &whole[2..]].concat()), None);
        // Cut in the table, in the frame header's marker, length or content.
        for n in [3, 4, 5, 10, 71, 72, 73, 75, 89] {
            assert_eq!(read(&whole[..n]), None, "cut at {n}");
        }
        assert_eq!(read(&whole[..90]), good, "whole frame header");
        // A table shorter than its 64 values; a frame header shorter than its three components.
        let mut short = whole.clone();
        short[5] = 12;
        assert_eq!(read(&short), None);
        let mut short = whole.clone();
        short[74] = 11;
        assert_eq!(read(&short), None);
    }

    /// "Save in another format" proposes what the original had (`Original::jpeg`): a JPEG at 92
    /// and 4:4:4 gives both; a PNG nothing (the window keeps 90 and 4:2:0).
    #[test]
    fn save_as_proposes_it() {
        let bytes = jpeg(92, Chroma::Full);
        let img = image::load_from_memory(&bytes).unwrap();
        assert_eq!(Original::with_meta(img.clone(), &bytes).jpeg, Some((92, Chroma::Full)));
        let png = Original::with_meta(img.clone(), &[]).encode(&Options { format: Format::Png, ..Options::default() }).unwrap();
        assert_eq!(Original::with_meta(img, &png).jpeg, None);
    }
}
