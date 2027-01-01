//! TIFFs whose colours are already multiplied by their transparency (associated alpha): `image` hands
//! them over as they are in the file, like those that are not, and everything here takes colours apart
//! from the transparency (TIFALF).

use std::io::Cursor;

use image::DynamicImage;
use tiff::decoder::Decoder;
use tiff::tags::{ExtraSamples, Tag};

/// `img`, read from the file `bytes`, with its colours apart from its transparency: divided by it
/// when the file is a TIFF that says they are multiplied. In place: no memory for a second picture.
pub(crate) fn apart(mut img: DynamicImage, bytes: &[u8]) -> DynamicImage {
    use DynamicImage::*;
    if !matches!(img, ImageRgba8(_) | ImageRgba16(_) | ImageRgba32F(_)) || !multiplied(bytes) {
        return img;
    }
    match &mut img {
        ImageRgba8(p) => divide(p, u8::MAX.into()),
        ImageRgba16(p) => divide(p, u16::MAX.into()),
        ImageRgba32F(p) => {
            for image::Rgba([r, g, b, a]) in p.pixels_mut() {
                if *a > 0.0 && a.is_finite() {
                    [r, g, b].into_iter().for_each(|c| *c /= *a);
                }
            }
        }
        _ => {}
    }
    img
}

/// Whether `bytes` are a TIFF whose picture, the one its header points at, says that its fourth
/// channel is a transparency multiplied into the three before it. With more colours than three
/// (`image` takes the fourth for the transparency all the same) nothing is certain: no.
fn multiplied(bytes: &[u8]) -> bool {
    let read = || {
        let mut file = Decoder::new(Cursor::new(bytes)).ok()?;
        let extra = file.get_tag_u16_vec(Tag::ExtraSamples).ok()?;
        let samples: u16 = file.get_tag_unsigned(Tag::SamplesPerPixel).ok()?;
        Some(extra.first() == Some(&ExtraSamples::AssociatedAlpha.to_u16()) && usize::from(samples) == 3 + extra.len())
    };
    read().unwrap_or(false)
}

/// The RGBA `samples`, whole numbers up to `max`, divided by their transparency, to the nearest: seen
/// over black they are again what the file had. Where nothing is seen, or nothing shows through, they
/// stay as they are; a colour above its transparency, which no file should have, stops at `max`.
fn divide<T: Copy + Into<u32> + TryFrom<u32>>(samples: &mut [T], max: u32) {
    for [colours @ .., a] in samples.as_chunks_mut::<4>().0 {
        let a: u32 = (*a).into();
        if a == 0 || a == max {
            continue;
        }
        for c in colours {
            // At the most 65535 × 65535 + 32767: it fits.
            if let Ok(v) = T::try_from((((*c).into() * max + a / 2) / a).min(max)) {
                *c = v;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::Color32;

    use super::*;
    use crate::batch::{Job, convert_with};
    use crate::encode::Format;
    use crate::tiff_file::tests::{Blocks, decoded, see_through};

    fn divided<T: Copy + Into<u32> + TryFrom<u32>>(mut pixel: [T; 4], max: u32) -> [T; 4] {
        divide(&mut pixel, max);
        pixel
    }

    /// Made-up colours. What the viewer draws, the colours multiplied again, is what the file had, for
    /// every transparency and every colour of 8 bits.
    #[test]
    fn colours_divided_by_their_transparency() {
        for (file, real) in [([100, 50, 25, 128], [199, 100, 50, 128]), ([9, 8, 7, 255], [9, 8, 7, 255]), ([9, 8, 7, 0], [9, 8, 7, 0]), ([200, 10, 0, 100], [255, 26, 0, 100]), ([1, 0, 0, 1], [255, 0, 0, 1])] {
            assert_eq!(divided::<u8>(file, 255), real);
        }
        assert_eq!(divided::<u16>([0x4000, 65535, 0, 0x8000], 65535), [0x8000, 65535, 0, 0x8000]);
        for a in 1..=255 {
            for c in 0..=a {
                let [r, g, b, _] = divided::<u8>([c, 0, a, a], 255);
                assert_eq!(Color32::from_rgba_unmultiplied(r, g, b, a), Color32::from_rgba_premultiplied(c, 0, a, a), "{c} of {a}");
            }
        }
    }

    /// The pixel every pixel of `img` is, a float as its bits.
    fn pixel(img: &DynamicImage) -> Vec<u64> {
        let all: Vec<Vec<u64>> = match img {
            DynamicImage::ImageRgba8(i) => i.pixels().map(|p| p.0.map(u64::from).to_vec()).collect(),
            DynamicImage::ImageRgba16(i) => i.pixels().map(|p| p.0.map(u64::from).to_vec()).collect(),
            DynamicImage::ImageRgba32F(i) => i.pixels().map(|p| p.0.map(|v| u64::from(v.to_bits())).to_vec()).collect(),
            _ => panic!("{:?}", img.color()),
        };
        assert!(all.iter().all(|p| *p == all[0]));
        all[0].clone()
    }

    /// Only the TIFFs that say so (ExtraSamples, 338, its first value 1) are divided, in every depth,
    /// order of the bytes and cut of the picture; one that says the contrary, says nothing, or whose
    /// fourth channel is not the transparency, stays as it was. Made-up colours.
    #[test]
    fn a_tiff_multiplied_by_its_transparency() {
        let float = |v: [f32; 4]| v.map(|v| u64::from(v.to_bits()));
        let depths = [
            (8, [100, 50, 25, 128], [199, 100, 50, 128]),
            (16, [0x4000, 0x2000, 0, 0x8000], [0x8000, 0x4000, 0, 0x8000]),
            (32, float([0.25, 0.125, 0.0, 0.5]), float([0.5, 0.25, 0.0, 0.5])),
            (32, float([0.25, 0.125, 0.0, 0.0]), float([0.25, 0.125, 0.0, 0.0])),
        ];
        for (bits, file, real) in depths {
            let five = [&file[..], &[7]].concat();
            for blocks in [Blocks::One, Blocks::Rows, Blocks::Tiles] {
                for made in see_through(blocks, bits, &[(&[1], &file)]) {
                    assert_eq!(pixel(&decoded(&made, 0)), real, "{bits} bits, {blocks:?}");
                }
                for (extra, samples, read) in [(&[2][..], &file[..], file), (&[], &file, file), (&[1, 0], &five, real), (&[1], &five, file)] as [(&[u64], &[u64], [u64; 4]); 4] {
                    let made = &see_through(blocks, bits, &[(extra, samples)])[0];
                    assert_eq!(pixel(&decoded(made, 0)), read, "{bits} bits, {blocks:?}, {extra:?}");
                }
            }
        }
    }

    /// The viewer draws the colours the file has; of several pages, each as it says itself; the picture
    /// of a material of a 3D model too (not a BigTIFF, which is not read there: it is known by its
    /// name alone).
    #[test]
    fn shown_as_it_is_multiplied() {
        let file = [100, 50, 25, 128];
        let kinds = see_through(Blocks::One, 8, &[(&[1], &file), (&[2], &file)]);
        for made in &kinds {
            assert_eq!(crate::decode::decode(made, "a.tif").unwrap().pixels()[0], Color32::from_rgba_premultiplied(100, 50, 25, 128));
            assert_eq!([0, 1].map(|n| pixel(&decoded(made, n))), [[199, 100, 50, 128], file]);
        }
        for made in &kinds[..2] {
            assert_eq!(pixel(&crate::model::picture(made).unwrap().0), [199, 100, 50, 128]);
        }
    }

    /// Saved in another file it has its real colours, and a new TIFF says they are not multiplied.
    #[test]
    fn saved_with_its_real_colours() {
        let made = &see_through(Blocks::One, 8, &[(&[1], &[100, 50, 25, 128])])[0];
        for format in [Format::Tiff, Format::Png] {
            let (name, saved, _) = convert_with(made, "a.tif", &Job { format: Some(format), ..Job::default() }, &|_| None, None).unwrap();
            assert_eq!(pixel(&crate::decode::decode_full(&saved, &name).unwrap()), [199, 100, 50, 128], "{name}");
            if format == Format::Tiff {
                let said = Decoder::new(Cursor::new(&saved)).unwrap().get_tag_u16_vec(Tag::ExtraSamples).unwrap();
                assert_eq!(said, [ExtraSamples::UnassociatedAlpha.to_u16()]);
            }
        }
    }
}
