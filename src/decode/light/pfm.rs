//! Portable FloatMap (PFM): a line of text for the kind, one for the size, one for the scale, then the
//! rows as 32-bit floats, the lowest first. ImageMagick gave it in 8 bits, cut at white.

use image::DynamicImage;

use crate::decode::Result;

/// The picture of a PFM, in colours ("PF") or in greys ("Pf"), in floats: its values times the size of
/// the scale, as ImageMagick reads them. Nothing is set aside for rows the file does not have.
pub(super) fn decode(bytes: &[u8]) -> Result<DynamicImage> {
    let mut rest = bytes;
    let mut word = || {
        rest = rest.trim_ascii_start();
        let end = rest.iter().position(u8::is_ascii_whitespace)?;
        let word = std::str::from_utf8(&rest[..end]).ok()?;
        rest = &rest[end..];
        Some(word)
    };
    let (kind, w, h, scale) = (word(), word(), word(), word());
    let channels = match kind {
        Some("PF") => 3,
        Some("Pf") => 1,
        _ => return Err("PFM: another kind of file".into()),
    };
    let side = |s: Option<&str>| s.and_then(|s| s.parse::<u32>().ok()).filter(|&v| v > 0).ok_or("PFM: no size");
    let (w, h) = (side(w)?, side(h)?);
    let scale = scale.and_then(|s| s.parse::<f32>().ok()).filter(|s| s.is_finite() && *s != 0.0).ok_or("PFM: no scale")?;
    crate::pixel_limit::check(w.into(), h.into())?;
    // One blank alone after the scale: the next byte is already of the picture. Within `check` the
    // product fits.
    let row = w as usize * channels * 4;
    let rows = rest.get(1..).and_then(|r| r.get(..row * h as usize)).ok_or("PFM: cut short")?;
    let value = |b: [u8; 4]| scale.abs() * if scale < 0.0 { f32::from_le_bytes(b) } else { f32::from_be_bytes(b) };
    let mut out = Vec::with_capacity(w as usize * h as usize * 3);
    for line in rows.chunks_exact(row).rev() {
        for &v in line.as_chunks::<4>().0 {
            out.extend(std::iter::repeat_n(value(v), 3 / channels));
        }
    }
    Ok(DynamicImage::ImageRgb32F(image::ImageBuffer::from_raw(w, h, out).ok_or("PFM: buffer")?))
}

#[cfg(test)]
mod tests {
    use image::DynamicImage;

    use crate::decode::{decode_full, thumbnail};

    /// A made-up PFM: `header`, then `values`, little or big endian.
    fn file(header: &str, values: &[f32], little: bool) -> Vec<u8> {
        let mut out = header.as_bytes().to_vec();
        values.iter().for_each(|v| out.extend(if little { v.to_le_bytes() } else { v.to_be_bytes() }));
        out
    }

    fn pixels(file: &[u8]) -> Vec<[f32; 3]> {
        let DynamicImage::ImageRgb32F(p) = super::decode(file).unwrap() else { panic!("not in floats") };
        p.pixels().map(|p| p.0).collect()
    }

    /// The values as they are, over white too, in both orders of the bytes; the lowest row is the first
    /// of the file; the size of the scale multiplies them, as ImageMagick did.
    #[test]
    fn values_as_in_the_file() {
        let values = [0.25, 0.5, 8.0, 0.0, 1.0, 1.5];
        for (header, little) in [("PF\n1 2\n-1.0\n", true), ("PF\n1 2\n1.0\n", false), ("PF 1 2 -1\n", true)] {
            assert_eq!(pixels(&file(header, &values, little)), [[0.0, 1.0, 1.5], [0.25, 0.5, 8.0]], "{header:?}");
        }
        assert_eq!(pixels(&file("PF\n1 1\n-2.0\n", &[0.25, 0.5, 4.0], true)), [[0.5, 1.0, 8.0]]);
        assert_eq!(pixels(&file("Pf\n2 2\n-1.0\n", &[0.25, 0.5, 2.0, 4.0], true)), [[2.0; 3], [4.0; 3], [0.25; 3], [0.5; 3]], "grey");
        assert_eq!(thumbnail(&file("Pf\n2 2\n-1.0\n", &[0.25; 4], true), "a.pfm", 64).unwrap().width(), 2);
    }

    /// A file shorter than it says, one of another kind or without a size is an error; a picture too
    /// large is refused by its header, and not handed to ImageMagick.
    #[test]
    fn refused() {
        assert!(super::decode(&file("PF\n1 2\n-1.0\n", &[0.5; 6], true)).is_ok());
        for (header, values) in [("PF\n1 2\n-1.0\n", 5), ("PF\n1 2\n-1.0", 0), ("PF\n0 2\n-1.0\n", 6), ("PF\n-1 2\n-1.0\n", 6), ("PF\n1 2\n0\n", 6), ("PF\n1 2\nNaN\n", 6), ("P6\n1 2\n255\n", 6), ("", 0)] {
            assert!(super::decode(&file(header, &vec![0.5; values], true)).is_err(), "{header:?}");
        }
        let large = decode_full(&file("PF\n60000 60000\n-1.0\n", &[0.5; 3], true), "a.pfm").unwrap_err();
        assert!(crate::pixel_limit::is_too_large(&large), "{large}");
    }
}
