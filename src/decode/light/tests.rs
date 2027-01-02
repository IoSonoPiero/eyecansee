//! LN-C5: how OpenEXR, Radiance HDR and PFM pictures are shown, and how a photo is written in them. Every
//! picture is made up here.

use std::io::Cursor;
use std::sync::Arc;

use image::{DynamicImage, ImageFormat, Rgb, Rgb32FImage, Rgba32FImage};

use super::shown;
use crate::encode::{Format, Options, Original};

/// A picture of 4 pixels a row, `colours` in order, as they are in each of the formats.
fn files(colours: &[[f32; 3]]) -> [(&'static str, Vec<u8>); 3] {
    let img = Rgb32FImage::from_fn(4, colours.len().div_ceil(4) as u32, |x, y| Rgb(colours.get((y * 4 + x) as usize).copied().unwrap_or_default()));
    let mut pfm = format!("PF\n4 {}\n-1.0\n", img.height()).into_bytes();
    img.rows().rev().flatten().flat_map(|p| p.0).for_each(|v| pfm.extend(v.to_le_bytes()));
    let made = |format| {
        let mut out = Cursor::new(Vec::new());
        DynamicImage::ImageRgb32F(img.clone()).write_to(&mut out, format).unwrap();
        out.into_inner()
    };
    [("a.exr", made(ImageFormat::OpenExr)), ("a.hdr", made(ImageFormat::Hdr)), ("a.pfm", pfm)]
}

/// The first `n` reds the file shows, at 8 bits.
fn reds(bytes: &[u8], name: &str, n: usize) -> Vec<u8> {
    crate::decode::decode_full(bytes, name).unwrap().to_rgb8().pixels().take(n).map(|p| p[0]).collect()
}

/// The values of the file itself, as `image` reads them.
fn inside(bytes: &[u8], format: ImageFormat) -> Rgb32FImage {
    image::load_from_memory_with_format(bytes, format).unwrap().to_rgb32f()
}

/// The light that a shown colour gives.
fn light_of(c: [f32; 3]) -> f32 {
    let linear = c.map(|v| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) });
    luminance(linear)
}

fn luminance([r, g, b]: [f32; 3]) -> f32 {
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// Each colour as it is shown in a picture of them all.
fn all_shown(colours: &[[f32; 3]]) -> Vec<[f32; 3]> {
    let img = Rgb32FImage::from_fn(colours.len() as u32, 1, |x, _| Rgb(colours[x as usize]));
    shown(DynamicImage::ImageRgb32F(img)).to_rgb32f().pixels().map(|p| p.0).collect()
}

fn close(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.abs_diff(*b) <= 1)
}

/// The middle grey (0.18) shows as a screen shows it, the same with and without bright lights in the
/// picture; what is over white keeps its steps. The same from the three formats, in the thumbnail, in the
/// viewer and whole.
#[test]
fn greys_as_on_a_screen_and_highlights_with_their_steps() {
    let grey = |v: f32| [v; 3];
    for (name, file) in files(&[0.0, 0.18, 0.5, 1.0].map(grey)) {
        assert!(close(&reds(&file, name, 4), &[0, 118, 188, 255]), "{name}: {:?}", reds(&file, name, 4));
    }
    for (name, file) in files(&[0.18, 0.5, 1.0, 2.0, 3.0, 4.0, 4.0, 4.0].map(grey)) {
        let got = reds(&file, name, 6);
        assert!(close(&got, &[118, 188, 243, 252, 254, 255]), "{name}: {got:?}");
        let whole = crate::decode::decode_full(&file, name).unwrap().to_rgb8();
        assert_eq!(crate::decode::thumbnail(&file, name, 64).unwrap().to_rgb8(), whole, "{name}");
        let viewer: Vec<[u8; 3]> = crate::decode::decode(&file, name).unwrap().pixels().iter().map(|c| [c.r(), c.g(), c.b()]).collect();
        assert_eq!(viewer, whole.pixels().map(|p| p.0).collect::<Vec<_>>(), "{name}");
    }
}

/// A point brighter in the file never shows darker than one less bright, whatever their colours: a made-up
/// sun whiter at its centre than around it, and colours of every kind up to 10000 times white.
#[test]
fn a_brighter_point_never_shows_darker() {
    let mut colours = vec![[10_000.0, 9000.0, 7000.0], [3.2, 3.0, 2.8], [2.0, 1.9, 1.6], [0.55, 0.7, 0.9]];
    for hue in [[1.0, 1.0, 1.0], [1.0, 0.9, 0.7], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 1.0, 0.0], [0.1, 0.3, 1.0]] {
        colours.extend([0.01, 0.3, 0.7, 0.79, 0.81, 0.95, 1.0, 1.05, 1.5, 4.0, 30.0, 900.0, 10_000.0].map(|k| hue.map(|v: f32| v * k)));
    }
    for most in [1.0f32, 1.2, 4.0, 10_001.0] {
        let kept: Vec<[f32; 3]> = colours.iter().filter(|c| c.iter().all(|v| *v <= most)).copied().collect();
        let mut pairs: Vec<([f32; 3], [f32; 3])> = kept.iter().copied().zip(all_shown(&kept)).collect();
        pairs.sort_by(|a, b| luminance(a.0).total_cmp(&luminance(b.0)));
        for p in pairs.windows(2) {
            assert!(light_of(p[1].1) >= light_of(p[0].1) - 1e-4, "up to {most}: {:?} shows as {:?}, {:?} as {:?}", p[0].0, p[0].1, p[1].0, p[1].1);
        }
        assert!(pairs.iter().all(|(_, c)| c.iter().all(|v| (0.0..=1.0).contains(v))), "up to {most}");
    }
}

/// Values that are no light (infinite, negative, not a number) do not change the rest of the picture: an
/// infinite one is white, the others are black.
#[test]
fn values_that_are_no_light_stay_where_they_are() {
    for top in [1.0, 4.0] {
        let sane = [0.02, 0.18, 0.5, top].map(|v| [v; 3]);
        let want = all_shown(&sane);
        let bad = [[f32::INFINITY; 3], [f32::INFINITY, 0.2, 0.2], [f32::NEG_INFINITY; 3], [f32::NAN; 3], [-5.0; 3], [f32::NAN, f32::INFINITY, -1.0]];
        for odd in bad {
            let got = all_shown(&[&sane[..], &[odd]].concat());
            assert_eq!(got[..4], want, "beside {odd:?}, up to {top}");
            // At 16 bits, the most a picture is shown or written with.
            let as_shown = if odd.contains(&f32::INFINITY) { [65_535.0; 3] } else { [0.0; 3] };
            assert_eq!(got[4].map(|v| (v * 65_535.0).round()), as_shown, "{odd:?}");
        }
        // One colour alone below black: the other two as they are.
        assert_eq!(all_shown(&[[0.5, -3.0, 0.5], [top; 3]])[0], all_shown(&[[0.5, 0.0, 0.5], [top; 3]])[0]);
    }
    // The largest number there is, a light like the others: the greys stay, white is where it is under a sun.
    let got = all_shown(&[[0.18; 3], [1.0; 3], [f32::MAX; 3]]);
    assert_eq!(got.iter().map(|c| (c[0] * 255.0).round() as u8).collect::<Vec<_>>(), [118, 243, 255]);
    // The transparency of a pixel too is a number in a file.
    let mut odd = Rgba32FImage::from_pixel(3, 1, image::Rgba([0.5, 0.5, 0.5, 1.0]));
    (odd[(1, 0)][3], odd[(2, 0)][3]) = (f32::NAN, 7.0);
    assert!(shown(DynamicImage::ImageRgba32F(odd)).to_rgba32f().pixels().all(|p| p[3] == 1.0));
}

/// A photo written in EXR or HDR is in linear light, as these formats are read by everyone, and opens as
/// it was: an EXR the same to the last of 16 bits, an HDR within what its 8 bits hold.
#[test]
fn a_photo_written_and_opened_again_is_the_same() {
    let photo = image::RgbImage::from_fn(256, 24, |x, y| if y < 8 { Rgb([x as u8; 3]) } else { Rgb([x as u8, (x * y % 256) as u8, (y * 9) as u8]) });
    let deep = image::ImageBuffer::from_fn(256, 256, |x, y| Rgb([(y * 256 + x) as u16, (x * 257) as u16, 65_535 - (y * 256 + x) as u16]));
    let written = |img: DynamicImage, format| Original::with_meta(img, &[]).encode(&Options { format, ..Options::default() }).unwrap();
    let opened = |file: &[u8], name: &str| crate::decode::decode_full(file, name).unwrap();
    let exr = written(DynamicImage::ImageRgb8(photo.clone()), Format::Exr);
    assert_eq!(opened(&exr, "a.exr").to_rgb8(), photo);
    assert_eq!(opened(&written(DynamicImage::ImageRgb16(deep.clone()), Format::Exr), "a.exr").to_rgb16(), deep);
    // Transparent ones too.
    let clear = image::RgbaImage::from_fn(256, 4, |x, y| image::Rgba([x as u8, 90, 200, (y * 60) as u8]));
    assert_eq!(opened(&written(DynamicImage::ImageRgba8(clear.clone()), Format::Exr), "a.exr").to_rgba8(), clear);
    let hdr = written(DynamicImage::ImageRgb8(photo.clone()), Format::Hdr);
    let back = opened(&hdr, "a.hdr").to_rgb8();
    assert!((0..256).all(|x| back[(x, 0)][0].abs_diff(x as u8) <= 2), "{:?}", back.pixels().take(256).map(|p| p[0]).collect::<Vec<_>>());
    for (file, format) in [(exr, ImageFormat::OpenExr), (hdr, ImageFormat::Hdr)] {
        let grey = inside(&file, format)[(128, 0)][0];
        assert!((grey - 0.2159).abs() < 0.002, "{format:?}: the grey 128 is {grey} in the file");
    }
}

/// From one of these formats to another, by Convert… and by Save as…, turned or smaller, what is over
/// white stays in the file as it was.
#[test]
fn over_white_kept_from_a_format_to_another() {
    let job = |format, size| crate::batch::Job { format: Some(format), options: Options { format, ..Options::default() }, size, turn: crate::transform::Turn::default().then(crate::transform::Op::Cw), ..Default::default() };
    let colours = [[0.18; 3], [4.0, 2.0, 1.0], [300.0; 3], [0.5; 3]];
    for (name, file) in files(&colours) {
        for (format, kind) in [(Format::Exr, ImageFormat::OpenExr), (Format::Hdr, ImageFormat::Hdr)] {
            let (_, converted, _) = crate::batch::convert_with(&file, name, &job(format, crate::batch::Size::Same), &|_| None, None).unwrap();
            let mut original = Original::with_meta_of(crate::decode::decode_full(&file, name).unwrap(), &file, name);
            original.scene = Some((Arc::new(file.clone()), Some(crate::transform::Turn::default())));
            let saved = original.encode(&Options { format, turn: crate::transform::Turn::default().then(crate::transform::Op::Cw), ..Options::default() }).unwrap();
            for (how, out) in [("Convert", converted), ("Save as", saved)] {
                let got = inside(&out, kind);
                assert_eq!(got.dimensions(), (1, 4), "{how}");
                let same = got.pixels().zip(&colours).all(|(a, b)| (0..3).all(|i| (a[i] - b[i]).abs() <= b[i].max(b[0]) * 0.01));
                assert!(same, "{name} to {format:?}, {how}: {:?}", got.pixels().collect::<Vec<_>>());
            }
        }
    }
}

/// A file that only ImageMagick reads, or that reaches it under another name, shows as the others.
#[cfg(feature = "magick")]
#[test]
fn the_same_through_imagemagick() {
    for (name, file) in files(&[[0.0; 3], [0.18; 3], [0.5; 3], [1.0; 3], [2.0, 1.5, 1.0], [4.0; 3], [0.2, 0.0, 3.0], [-1.0, 0.5, 0.5]]) {
        // An ImageMagick built without OpenEXR reads none.
        let Ok(got) = crate::decode::magick::magick(&file, None) else {
            assert_eq!(name, "a.exr");
            continue;
        };
        let want = crate::decode::decode_full(&file, name).unwrap().to_rgb8();
        assert!(close(got.to_rgb8().as_raw(), want.as_raw()), "{name}: {:?} for {:?}", got.to_rgb8().as_raw(), want.as_raw());
    }
    // An HDR with the other first line, which only ImageMagick reads: its values kept as those of the others.
    let [_, (_, hdr), _] = files(&[[0.18; 3], [4.0; 3]]);
    let other = [b"#?RGBE", hdr.strip_prefix(b"#?RADIANCE").unwrap()].concat();
    let most = super::scene(&other).expect("not read").to_rgb32f().iter().copied().fold(0.0, f32::max);
    assert!((most - 4.0).abs() < 0.1, "{most}");
}
