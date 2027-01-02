//! Pictures in linear light (OpenEXR, Radiance HDR, PFM; LN-C5): their values are amounts of light, which do
//! not end at white, and not those of a screen. Here the one way they are shown, for all who read a
//! picture, and how one is written in them.

use std::io::Cursor;

use image::{DynamicImage, ImageFormat, ImageReader};
use rayon::prelude::*;

use crate::encode::Format;

// Portable FloatMap: in `decode/light/pfm.rs`.
mod pfm;

/// With lights over white in the picture, those up to here show as they are all the same: the others
/// share what is left up to white, each with its step.
const KNEE: f32 = 0.8;
/// More light than any picture has: with the largest numbers a file holds the sums below do not work.
const MOST: f32 = 1e15;
/// Pixels a thread takes at a time.
const SHARE: usize = 1 << 14;

/// `img`, read from a file of the `format`, as it is shown.
pub(crate) fn of(img: DynamicImage, format: Option<ImageFormat>) -> DynamicImage {
    if in_light(format) { shown(img) } else { img }
}

fn in_light(format: Option<ImageFormat>) -> bool {
    matches!(format, Some(ImageFormat::OpenExr | ImageFormat::Hdr))
}

/// Whether a file EyeCanSee writes in `format` is one of these.
pub(crate) fn holds(format: Format) -> bool {
    matches!(format, Format::Exr | Format::Hdr)
}

/// Whether the file `bytes` is one of these, by its content.
pub(crate) fn is(bytes: &[u8]) -> bool {
    // The other first line of an HDR, which only ImageMagick reads.
    is_pfm(bytes) || bytes.starts_with(b"#?RGBE") || in_light(image::guess_format(bytes).ok())
}

fn is_pfm(bytes: &[u8]) -> bool {
    matches!(bytes, [b'P', b'F' | b'f', blank, ..] if blank.is_ascii_whitespace())
}

/// The PFM `bytes` as it is shown.
pub(super) fn of_pfm(bytes: &[u8]) -> super::Result<DynamicImage> {
    pfm::decode(bytes).map(shown)
}

/// The values of the file `bytes` as they are, not as they are shown: to write them in another of these
/// formats. `None` for other files, and for one that cannot be read.
pub(crate) fn scene(bytes: &[u8]) -> Option<DynamicImage> {
    if !is(bytes) {
        return None;
    }
    if is_pfm(bytes) {
        return pfm::decode(bytes).ok();
    }
    let own = || super::whole(ImageReader::new(Cursor::new(bytes)).with_guessed_format().ok()?.into_decoder().ok()?).ok();
    // As `decode_full`: what its own reader cannot open, such as an EXR compressed with loss (DWAA).
    own().or_else(|| {
        let format = if bytes.starts_with(b"#?") { "hdr" } else { "exr" };
        super::magick::values(bytes, Some(format)).ok().filter(|(_, light)| *light).map(|(img, _)| img)
    })
}

/// The OpenEXR or Radiance HDR (`format`) file of `scene`, its values as they are; on white in an HDR,
/// which has no transparency.
pub(crate) fn written(scene: DynamicImage, format: Format) -> Result<Vec<u8>, String> {
    let (scene, kind) = match (scene, format) {
        (scene, Format::Exr) => (scene, ImageFormat::OpenExr),
        (DynamicImage::ImageRgba32F(p), _) => {
            let on_white = image::ImageBuffer::from_fn(p.width(), p.height(), |x, y| {
                let [r, g, b, a] = p[(x, y)].0;
                image::Rgb([r, g, b].map(|v| v * a + 1.0 - a))
            });
            (DynamicImage::ImageRgb32F(on_white), ImageFormat::Hdr)
        }
        (scene, _) => (scene, ImageFormat::Hdr),
    };
    let mut out = Cursor::new(Vec::new());
    scene.write_to(&mut out, kind).map_err(|e| e.to_string())?;
    Ok(out.into_inner())
}

/// The picture in linear light `img` (floats) as a screen shows it: with nothing over white, each value as
/// it is; otherwise the highlights closer together, up to white. By the brightness of each pixel, not
/// colour by colour: a point brighter than another never shows darker. In its own pixels, without a copy.
pub(super) fn shown(mut img: DynamicImage) -> DynamicImage {
    match &mut img {
        DynamicImage::ImageRgb32F(p) => show::<3>(p),
        DynamicImage::ImageRgba32F(p) => show::<4>(p),
        _ => {}
    }
    img
}

fn show<const N: usize>(samples: &mut [f32]) {
    let pixels = samples.as_chunks_mut::<N>().0;
    // An infinite value is no light to compare the others with: one alone changed the whole picture.
    let finite = |p: &&[f32; N]| !p[..3].contains(&f32::INFINITY);
    let brightest = pixels.par_chunks(SHARE).map(|part| part.iter().filter(finite).map(|p| brightness(light(p))).fold(0.0, f32::max)).reduce(|| 0.0, f32::max);
    pixels.par_chunks_mut(SHARE).for_each(|part| {
        for p in part {
            let colour = on_screen(light(p), brightest);
            p[..3].copy_from_slice(&colour);
            if let Some(alpha) = p.get_mut(3) {
                *alpha = if alpha.is_nan() { 1.0 } else { alpha.clamp(0.0, 1.0) };
            }
        }
    });
}

/// The colour of `pixel` without what is no light: 0 for a negative value or one that is not a number,
/// `MOST` for an infinite one.
fn light(pixel: &[f32]) -> [f32; 3] {
    [pixel[0], pixel[1], pixel[2]].map(|v| if v > 0.0 { v.min(MOST) } else { 0.0 })
}

/// How bright a colour is to the eye, 1 for white: never more than its largest value, roundings aside.
fn brightness([r, g, b]: [f32; 3]) -> f32 {
    (0.2126 * r + 0.7152 * g + 0.0722 * b).min(r.max(g).max(b))
}

/// The colour `c` on the screen, in a picture whose `brightest` pixel is so bright.
fn on_screen(c: [f32; 3], brightest: f32) -> [f32; 3] {
    let (own, most) = (brightness(c), c[0].max(c[1]).max(c[2]));
    let high = brightest > 1.0 && own > KNEE;
    if !high && most <= 1.0 {
        return c.map(to_screen);
    }
    // Hardly changed just over the knee, white for the brightest.
    let to = if high {
        let (v, top) = ((own - KNEE) / (1.0 - KNEE), (brightest - KNEE) / (1.0 - KNEE));
        KNEE + (1.0 - KNEE) * v * (1.0 + v / top / top) / (1.0 + v)
    } else {
        own
    };
    let to = to.min(1.0);
    let (c, most) = (c.map(|v| v * (to / own)), most * (to / own));
    // A colour no screen shows so bright goes towards white, as bright as it was.
    let keep = if most > 1.0 { (1.0 - to) / (most - to) } else { 1.0 };
    c.map(|v| to_screen((to + (v - to) * keep).min(1.0)))
}

/// The curve of sRGB.
fn to_screen(v: f32) -> f32 {
    if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }
}

/// The picture `img` (floats), as a screen shows it, in linear light: for a file of these formats.
pub(crate) fn linear(mut img: DynamicImage) -> DynamicImage {
    fn each<const N: usize>(samples: &mut [f32]) {
        let back = |v: f32| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
        samples.as_chunks_mut::<N>().0.par_chunks_mut(SHARE).for_each(|part| part.iter_mut().flat_map(|p| &mut p[..3]).for_each(|v| *v = back(*v)));
    }
    match &mut img {
        DynamicImage::ImageRgb32F(p) => each::<3>(p),
        DynamicImage::ImageRgba32F(p) => each::<4>(p),
        _ => {}
    }
    img
}

#[cfg(test)]
mod tests;
