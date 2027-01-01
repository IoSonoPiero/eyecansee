//! JPEG 2000 (hayro-jpeg2000), its colours turned to sRGB by the profile it carries.

use image::{DynamicImage, ImageDecoder};
use moxcms::{ColorProfile, Layout, TransformOptions};

use super::Result;

/// The picture of a JPEG 2000 file. Since 0.5, hayro-jpeg2000 hands over grey and RGB pictures as
/// stored, with their colour profile apart: applied here as 0.4 did inside, so they look the same.
pub(super) fn decode(bytes: &[u8]) -> Result<DynamicImage> {
    let mut decoder = hayro_jpeg2000::Image::new(bytes, &Default::default())?;
    let icc = decoder.icc_profile()?;
    let mut image = super::whole(decoder)?;
    if let Some(icc) = icc {
        to_srgb(&mut image, &icc);
    }
    Ok(image)
}

/// The pixels of `image` turned from the profile `icc` to sRGB, with moxcms and its default
/// options as in hayro-jpeg2000 0.4; left as they are when moxcms cannot use the profile, as then.
fn to_srgb(image: &mut DynamicImage, icc: &[u8]) {
    let (layout, pixels): (Layout, &mut [u8]) = match image {
        DynamicImage::ImageLuma8(p) => (Layout::Gray, p),
        DynamicImage::ImageLumaA8(p) => (Layout::GrayAlpha, p),
        DynamicImage::ImageRgb8(p) => (Layout::Rgb, p),
        DynamicImage::ImageRgba8(p) => (Layout::Rgba, p),
        _ => return,
    };
    let srgb = ColorProfile::new_srgb();
    let Ok(transform) = ColorProfile::new_from_slice(icc).and_then(|p| p.create_transform_8bit(layout, &srgb, layout, TransformOptions::default())) else { return };
    // A piece at a time: a copy of the whole picture took as much memory as the picture.
    let mut stored = Vec::new();
    for piece in pixels.chunks_mut(layout.channels() << 16) {
        stored.clear();
        stored.extend_from_slice(piece);
        if transform.transform(&stored, piece).is_err() {
            piece.copy_from_slice(&stored);
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use moxcms::{ColorProfile, Layout, TransformOptions};

    /// A JPEG 2000 codestream of `side`×`side` pixels and `channels` 8-bit channels whose every
    /// packet is empty: each sample decodes to 128, the middle of the range.
    fn grey_codestream(side: u32, channels: u16) -> Vec<u8> {
        let mut c = vec![0xff, 0x4f]; // SOC
        c.extend([0xff, 0x51]); // SIZ: one tile, no offsets
        c.extend((38 + 3 * channels).to_be_bytes());
        c.extend([0, 0]);
        for v in [side, side, 0, 0, side, side, 0, 0] {
            c.extend(v.to_be_bytes());
        }
        c.extend(channels.to_be_bytes());
        for _ in 0..channels {
            c.extend([7, 1, 1]); // 8 bits unsigned, no subsampling
        }
        // COD: one layer, no colour transform, no wavelet levels, 64×64 blocks, reversible 5/3.
        c.extend([0xff, 0x52, 0, 12, 0, 0, 0, 1, 0, 0, 4, 4, 0, 1]);
        c.extend([0xff, 0x5c, 0, 4, 0x40, 0x40]); // QCD: no quantisation, 2 guard bits
        let psot = 12 + 2 + u32::from(channels);
        c.extend([0xff, 0x90, 0, 10, 0, 0]); // SOT
        c.extend(psot.to_be_bytes());
        c.extend([0, 1, 0xff, 0x93]); // one tile-part, SOD
        c.extend(std::iter::repeat_n(0, channels.into())); // an empty packet per channel
        c.extend([0xff, 0xd9]); // EOC
        c
    }

    fn boxed(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut b = u32::try_from(8 + body.len()).unwrap().to_be_bytes().to_vec();
        b.extend(kind);
        b.extend(body);
        b
    }

    /// A 4×4 JP2 file around `grey_codestream`: its colour (the body of the `colr` box) and, when
    /// the last channel is alpha, the channel definitions.
    fn jp2(channels: u16, alpha: bool, colr: &[u8]) -> Vec<u8> {
        let mut ihdr = [4u32.to_be_bytes(), 4u32.to_be_bytes()].concat();
        ihdr.extend(channels.to_be_bytes());
        ihdr.extend([7, 7, 0, 0]);
        let mut header = [boxed(b"ihdr", &ihdr), boxed(b"colr", colr)].concat();
        if alpha {
            let mut cdef = channels.to_be_bytes().to_vec();
            for i in 0..channels {
                let (kind, of) = if i + 1 == channels { (1u16, 0u16) } else { (0, i + 1) };
                cdef.extend([i.to_be_bytes(), kind.to_be_bytes(), of.to_be_bytes()].concat());
            }
            header.extend(boxed(b"cdef", &cdef));
        }
        let signature = [0, 0, 0, 12, b'j', b'P', b' ', b' ', 0x0d, 0x0a, 0x87, 0x0a];
        [&signature[..], &boxed(b"ftyp", b"jp2 \0\0\0\0jp2 "), &boxed(b"jp2h", &header), &boxed(b"jp2c", &grey_codestream(4, channels))].concat()
    }

    /// A JP2 whose colours are described by the ICC profile `icc`.
    fn with_profile(icc: &[u8], channels: u16, alpha: bool) -> Vec<u8> {
        jp2(channels, alpha, &[&[2, 0, 0][..], icc].concat())
    }

    /// Every pixel of `image`, as bytes.
    fn pixels(image: &DynamicImage, channels: usize) -> Vec<&[u8]> {
        image.as_bytes().chunks(channels).collect()
    }

    /// The colours of a picture with a grey or RGB profile other than sRGB, alpha or not, turned
    /// to sRGB with moxcms, as hayro-jpeg2000 0.4 did and the viewer showed them (since 0.5 the
    /// decoder hands them over as stored, with the profile).
    #[test]
    fn profile_turned_to_srgb() {
        let pro_photo = ColorProfile::new_pro_photo_rgb().encode().unwrap();
        let linear_grey = ColorProfile::new_gray_with_gamma(1.0).encode().unwrap();
        for (icc, channels, alpha, layout) in [
            (&pro_photo, 3, false, Layout::Rgb),
            (&pro_photo, 4, true, Layout::Rgba),
            (&linear_grey, 1, false, Layout::Gray),
            (&linear_grey, 2, true, Layout::GrayAlpha),
        ] {
            let stored = vec![128; channels.into()];
            let mut want = stored.clone();
            let srgb = ColorProfile::new_srgb();
            let to = ColorProfile::new_from_slice(icc).unwrap().create_transform_8bit(layout, &srgb, layout, TransformOptions::default());
            to.unwrap().transform(&stored, &mut want).unwrap();
            assert_ne!(want[0], 128, "{layout:?}: the profile moves the grey");
            let image = decode(&with_profile(icc, channels, alpha)).unwrap();
            assert_eq!((image.width(), image.height(), image.color().channel_count()), (4, 4, channels as u8), "{layout:?}");
            assert!(pixels(&image, channels.into()).iter().all(|p| *p == want), "{layout:?}: {:?}, not {want:?}", pixels(&image, channels.into())[0]);
        }
    }

    /// Pictures in sRGB or plain grey, and a profile moxcms cannot read, stay as stored: as
    /// hayro-jpeg2000 0.4 left them.
    #[test]
    fn srgb_and_unreadable_profiles_kept() {
        let mut unreadable = vec![0; 132]; // not a real profile: an RGB header and nothing else
        unreadable[..4].copy_from_slice(&132u32.to_be_bytes());
        unreadable[16..20].copy_from_slice(b"RGB ");
        unreadable[36..40].copy_from_slice(b"acsp");
        for (file, channels) in [
            (jp2(3, false, &[1, 0, 0, 0, 0, 0, 16]), 3), // enumerated sRGB
            (jp2(1, false, &[1, 0, 0, 0, 0, 0, 17]), 1), // enumerated grey
            (with_profile(&unreadable, 3, false), 3),
        ] {
            let image = decode(&file).unwrap();
            assert!(pixels(&image, channels).iter().all(|p| p.iter().all(|&v| v == 128)), "{channels}: {:?}", pixels(&image, channels)[0]);
        }
    }
}
