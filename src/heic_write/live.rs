//! The HEIC tests with a real FFmpeg (`#[ignore]`): the system's, or the downloaded one with
//! `EYECANSEE_FFMPEG_DOWNLOADED=1` (in `XDG_DATA_HOME`), as `ffmpeg_matrix_live`. Every encoder
//! that FFmpeg has: odd sides, colours read back by EyeCanSee and by FFmpeg itself, metadata,
//! 10 bits, transparency, the smallest pictures.

use std::path::{Path, PathBuf};

use image::{DynamicImage, GenericImageView, Rgb, RgbImage};

use super::tests::with_libheif::{kept_meta, original, saved};
use super::*;
use crate::encode::{Options, Original};

/// The FFmpeg the program would take, by the choice in the test's environment.
fn found() -> Ready {
    if std::env::var_os("EYECANSEE_FFMPEG_DOWNLOADED").is_some() {
        crate::engine::set_choice(EngineChoice::Downloaded);
    }
    let c = current_candidates();
    let r = probe(&c).unwrap_or_else(|| panic!("no FFmpeg that writes HEIC among {c:?}"));
    println!("{c:?} → {r:?}");
    r
}

/// Each HEVC encoder of `program` that writes a HEIC, with its 10 bits or not.
pub(crate) fn every_encoder(program: &Path) -> Vec<Ready> {
    let small = DynamicImage::new_rgb8(17, 9);
    let b = crate::encode::Blocks::default();
    let works = |r: &Ready, ten: bool| encode_with(&small, 50, ten, &b, r, &Arc::default(), None).is_ok_and(|h| luma_bits(&h) == Some(if ten { 10 } else { 8 }));
    Encoder::ALL
        .into_iter()
        .map(|encoder| Ready { program: program.to_path_buf(), encoder, ten_bit: false })
        .filter(|r| works(r, false))
        .map(|r| Ready { ten_bit: works(&r, true), ..r })
        .collect()
}

/// Pure colours, each in a patch, on a gradient; their centres are where they are looked at.
const PATCHES: [(u32, u32, [u8; 3]); 6] = [(120, 120, [255, 0, 0]), (360, 120, [0, 255, 0]), (600, 120, [0, 0, 255]), (840, 120, [255, 255, 255]), (1080, 120, [0, 0, 0]), (1320, 120, [128, 128, 128])];

fn patches(w: u32, h: u32) -> RgbImage {
    RgbImage::from_fn(w, h, |x, y| {
        PATCHES.iter().find(|(px, py, _)| x.abs_diff(*px) < 80 && y.abs_diff(*py) < 80).map_or(Rgb([(x * 255 / w) as u8, (y * 255 / h) as u8, 96]), |p| Rgb(p.2))
    })
}

/// Each patch's colour where it is, within `tolerance`, in `rgb` (`w` pixels a row).
fn patches_kept(rgb: &[u8], w: u32, tolerance: u8, who: &str) {
    for (x, y, c) in PATCHES {
        let i = ((y * w + x) * 3) as usize;
        let got = &rgb[i..i + 3];
        assert!(got.iter().zip(c).all(|(g, c)| g.abs_diff(c) <= tolerance), "{who}: at {x},{y} {got:?} for {c:?}");
    }
}

fn psnr(a: &[u8], b: &[u8]) -> f64 {
    let mse = a.iter().zip(b).map(|(x, y)| (f64::from(*x) - f64::from(*y)).powi(2)).sum::<f64>() / a.len() as f64;
    10.0 * (255.0f64 * 255.0 / mse.max(1e-9)).log10()
}

/// The picture as FFmpeg itself decodes the file, in RGB, and its width: another decoder than
/// libheif's, to see that both read the colours the same (matrix and range written in the stream).
/// FFmpeg 9 crops odd sides to the even ones below (1441 × 961 → 1440 × 960).
fn ffmpeg_rgb(program: &Path, heic: &[u8], w: u32, h: u32) -> (Vec<u8>, u32) {
    let dir = std::env::temp_dir().join(format!("eyecansee-heic-live-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("x.heic");
    std::fs::write(&file, heic).unwrap();
    let out = crate::ffmpeg::command(program).args(["-hide_banner", "-loglevel", "error", "-i"]).arg(&file).args(["-frames:v", "1", "-f", "rawvideo", "-pix_fmt", "rgb24", "-"]).output().unwrap();
    std::fs::remove_dir_all(dir).unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let n = out.stdout.len() as u32 / 3;
    let even = |v: u32| v & !1;
    let width = [w, even(w), w.next_multiple_of(2)].into_iter().find(|&fw| [h, even(h), h.next_multiple_of(2)].iter().any(|&fh| fw * fh == n));
    (out.stdout, width.unwrap_or_else(|| panic!("FFmpeg gave {n} pixels for {w} × {h}")))
}

#[test]
#[ignore = "needs FFmpeg with libx265 or libkvazaar"]
fn heic_live() {
    let ready = found();
    for r in every_encoder(&ready.program) {
        println!("{:?}, 10 bits: {}", r.encoder, r.ten_bit);
        odd_sides(&r);
        if r.ten_bit {
            ten_bits(&r);
        }
        see_through(&r);
        for (w, h) in [(1, 1), (3, 5), (16, 16), (17, 1)] {
            let heic = saved(&original(DynamicImage::new_rgb8(w, h)), Options::default(), &r).unwrap_or_else(|e| panic!("{w} × {h}: {e}"));
            let back = crate::decode::decode_full(&heic, "x.heic").unwrap();
            assert_eq!((back.width(), back.height()), (w, h));
        }
    }
}

/// 1441 × 961 with every metadata: the size, the colours (EyeCanSee and FFmpeg), the metadata.
fn odd_sides(r: &Ready) {
    let src = patches(1441, 961);
    let t = std::time::Instant::now();
    let heic = saved(&original(DynamicImage::ImageRgb8(src.clone())), Options { heic_quality: 80, ..Options::default() }, r).unwrap();
    println!("  1441 × 961: {} bytes in {:?}", heic.len(), t.elapsed());
    let back = crate::decode::decode_full(&heic, "x.heic").unwrap().to_rgb8();
    assert_eq!(back.dimensions(), (1441, 961));
    let p = psnr(back.as_raw(), src.as_raw());
    println!("  PSNR {p:.1} dB");
    assert!(p > 35.0, "PSNR {p}");
    patches_kept(back.as_raw(), 1441, 8, "EyeCanSee");
    let (rgb, w) = ffmpeg_rgb(&r.program, &heic, 1441, 961);
    patches_kept(&rgb, w, 10, "FFmpeg");
    kept_meta(&heic, 1441, 961);
}

/// A 16-bit picture saved in 10 bits: 10 bits in the file, read back.
fn ten_bits(r: &Ready) {
    let src = patches(1441, 961);
    let deep = DynamicImage::ImageRgb16(image::ImageBuffer::from_fn(1441, 961, |x, y| image::Rgb(src.get_pixel(x, y).0.map(|v| u16::from(v) * 257))));
    let heic = saved(&original(deep), Options { heic_quality: 80, heic_ten_bit: true, ..Options::default() }, r).unwrap();
    let ctx = libheif_rs::HeifContext::read_from_bytes(&heic).unwrap();
    let h = ctx.primary_image_handle().unwrap();
    assert_eq!((h.luma_bits_per_pixel(), h.chroma_bits_per_pixel()), (10, 10));
    let back = crate::decode::decode_full(&heic, "x.heic").unwrap().to_rgb8();
    let p = psnr(back.as_raw(), src.as_raw());
    println!("  10 bits: {} bytes, PSNR {p:.1} dB", heic.len());
    assert!(p > 35.0, "PSNR {p}");
    patches_kept(back.as_raw(), 1441, 8, "EyeCanSee, 10 bits");
    kept_meta(&heic, 1441, 961);
}

/// Transparency in steps, read back; a picture all opaque has none in the file.
fn see_through(r: &Ready) {
    let src = image::RgbaImage::from_fn(65, 47, |x, y| image::Rgba([200, (y * 5) as u8, 40, if x < 20 { 255 } else { (x * 3) as u8 }]));
    let heic = saved(&original(DynamicImage::ImageRgba8(src.clone())), Options { heic_quality: 90, ..Options::default() }, r).unwrap();
    let ctx = libheif_rs::HeifContext::read_from_bytes(&heic).unwrap();
    assert!(ctx.primary_image_handle().unwrap().has_alpha_channel());
    let back = crate::decode::decode_full(&heic, "x.heic").unwrap().to_rgba8();
    for (x, y) in [(5, 5), (30, 20), (50, 40), (64, 46)] {
        let (a, b) = (src.get_pixel(x, y)[3], back.get_pixel(x, y)[3]);
        assert!(a.abs_diff(b) <= 6, "alpha at {x},{y}: {b} for {a}");
    }
    let opaque = image::RgbaImage::from_pixel(32, 32, image::Rgba([1, 2, 3, 255]));
    let heic = saved(&original(DynamicImage::ImageRgba8(opaque)), Options::default(), r).unwrap();
    assert!(!libheif_rs::HeifContext::read_from_bytes(&heic).unwrap().primary_image_handle().unwrap().has_alpha_channel());
}

/// For `ffmpeg_matrix_live`: every encoder of `program` × quality × bits × transparency, each
/// must make a file EyeCanSee reads back at its size.
pub(crate) fn heic_matrix(program: &Path, runs: &mut usize, failed: &mut Vec<String>) {
    let found = every_encoder(program);
    println!("HEIC: {:?}", found.iter().map(|r| (r.encoder, r.ten_bit)).collect::<Vec<_>>());
    let picture = |alpha: bool| {
        let rgb = patches(161, 91);
        match alpha {
            false => DynamicImage::ImageRgb8(rgb),
            true => DynamicImage::ImageRgba8(image::RgbaImage::from_fn(161, 91, |x, y| {
                let [r, g, b] = rgb.get_pixel(x, y).0;
                image::Rgba([r, g, b, (x + y) as u8])
            })),
        }
    };
    for r in found {
        for quality in [90, 50, 10] {
            for ten in [false, true].into_iter().filter(|t| !t || r.ten_bit) {
                for alpha in [false, true] {
                    *runs += 1;
                    let what = format!("HEIC {:?} quality {quality} 10 bits {ten} alpha {alpha}", r.encoder);
                    let back = encode_with(&picture(alpha), quality, ten, &crate::encode::Blocks::default(), &r, &Arc::default(), None).and_then(|h| crate::decode::decode_full(&h, "x.heic"));
                    match back {
                        Ok(b) if (b.width(), b.height()) == (161, 91) => println!("{what}: ok"),
                        Ok(b) => failed.push(format!("{what}: read back {} × {}", b.width(), b.height())),
                        Err(e) => failed.push(format!("{what}: {e}")),
                    }
                }
            }
        }
    }
}

/// `EYECANSEE_HEIC_FILES`: files (paths separated by `|`) or a folder of HEIC files. Each opened as
/// the program opens it, saved as HEIC as Save as… does (10 bits from a 16-bit picture, when
/// FFmpeg has them) and read back: its size, how close, what metadata the HEIC has. With
/// `EYECANSEE_HEIC_OUT`, each HEIC is written in that folder.
#[test]
#[ignore = "needs FFmpeg and files: EYECANSEE_HEIC_FILES"]
fn heic_files_live() {
    let files = crate::test_skip::needed("EYECANSEE_HEIC_FILES").into_string().unwrap();
    let ready = found();
    let paths: Vec<PathBuf> = match std::fs::read_dir(&files) {
        Ok(dir) => {
            let mut p: Vec<PathBuf> = dir.map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("heic") || e.eq_ignore_ascii_case("heif"))).collect();
            p.sort();
            p
        }
        Err(_) => files.split('|').map(PathBuf::from).collect(),
    };
    let out = std::env::var_os("EYECANSEE_HEIC_OUT").map(PathBuf::from);
    for path in paths {
        let bytes = std::fs::read(&path).unwrap();
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let img = crate::decode::decode_full(&bytes, &name).unwrap_or_else(|e| panic!("{name}: {e}"));
        let deep = matches!(img, DynamicImage::ImageRgb16(_) | DynamicImage::ImageRgba16(_));
        let original = Original::with_meta_of(img, &bytes, &name);
        let heic = saved(&original, Options { heic_ten_bit: deep && ready.ten_bit, ..Options::default() }, &ready).unwrap_or_else(|e| panic!("{name}: {e}"));
        let back = crate::decode::decode_full(&heic, "x.heic").unwrap();
        assert_eq!(back.dimensions(), original.image.dimensions(), "{name}");
        let p = psnr(back.to_rgb8().as_raw(), original.image.to_rgb8().as_raw());
        let x = crate::meta_write::read(&heic, None);
        let exif = crate::meta::exif_chunk(&heic);
        println!("{name}: {:?} {}, {} → {} bytes, {} bits, PSNR {p:.1} dB", original.image.dimensions(), if deep { "16 bits" } else { "8 bits" }, bytes.len(), heic.len(), luma_bits(&heic).unwrap_or(0));
        println!("  written: EXIF {:?} GPS {}, XMP {:?}, ICC {:?}", exif.as_ref().map(Vec::len), exif.as_deref().is_some_and(crate::meta_strip::exif_has_position), x.xmp.as_ref().map(Vec::len), x.icc.as_ref().map(Vec::len));
        if let Some(dir) = &out {
            std::fs::write(dir.join(path.with_extension("heic").file_name().unwrap()), &heic).unwrap();
        }
    }
}
