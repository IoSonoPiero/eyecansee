//! Decoding: one dedicated decoder per family of formats, chosen from the extension,
//! and ImageMagick as a fallback when the dedicated decoder fails or does not exist.

use std::error::Error;
use std::io::Cursor;
use std::sync::{Arc, OnceLock};

use eframe::egui::ColorImage;
use image::{DynamicImage, ImageDecoder, ImageReader, RgbaImage};
use rawler::decoders::RawDecodeParams;
use rawler::imgop::develop::RawDevelop;
use rawler::rawsource::RawSource;
use resvg::{tiny_skia, usvg};

type Result<T> = std::result::Result<T, Box<dyn Error + Send + Sync>>;

// ImageMagick (R21): in `decode/magick.rs`, still reached as `crate::decode::…`.
mod magick;
use magick::*;
// The door to ImageMagick tried with it missing (#389).
#[cfg(test)]
mod magick_missing;
// The Canon CR3 files kept from ImageMagick.
#[cfg(test)]
mod magick_cr3;
#[cfg(test)]
pub(crate) use magick_cr3::cr3_start;

// The layers of an XCF, from its header (audit 27/11, R11, Q11): in `decode/xcf.rs`.
#[cfg(feature = "magick")]
mod xcf;

// The types of the `.desktop` against the formats opened (audit 7.11): in `decode/desktop_types.rs`.
#[cfg(test)]
pub(crate) mod desktop_types;

// JPEG 2000, its colour profile applied (hayro-jpeg2000 0.5 and later): in `decode/jp2.rs`.
mod jp2;

// Pictures in linear light (OpenEXR, Radiance HDR, PFM; LN-C5): in `decode/light.rs`.
pub(crate) mod light;

// The colours of a TIFF already multiplied by its transparency (TIFALF): in `decode/tiff_alpha.rs`.
pub(crate) mod tiff_alpha;

// Why a picture was not decoded, a damaged file apart (D436): in `decode/damaged.rs`.
pub(crate) mod damaged;
// A picture that opens without its end (JXLTRONCO): in `decode/cut.rs`.
pub(crate) mod cut;
pub use damaged::Failed;

// The size of a picture as it is shown (D238): in `decode/shown_size.rs`.
mod shown_size;
pub use shown_size::{header_shown, quarter};

// The depth of SVGs (audit 27/11, DS2): in `decode/svg_limit.rs`.
mod svg_depth;
// The font of the letters a font lacks (E.34): in `decode/svg_fallback.rs`.
mod svg_fallback;
mod svg_limit;
mod svg_made;
// The memory resvg takes to draw an SVG (DS2N): in `decode/svg_layers.rs`.
mod svg_layers;
// The pixels its shapes paint (E.53): in `decode/svg_painted.rs`.
mod svg_painted;
// What tiny-skia cannot draw of an SVG (E.40, E.41, E.42): in `decode/svg_strokes.rs`.
mod svg_strokes;
#[cfg(test)]
use svg_limit::SVG_MAX_DEPTH;
pub(crate) use svg_limit::svg_size;
use svg_limit::svg_tree;
pub use magick::{MISSING as MAGICK_MISSING, is_magick, magick_meta, present as magick_present};
#[cfg(feature = "magick")]
pub(crate) use magick::magick_init;
pub(crate) use magick::{is_cr3, is_cr3_name};
#[cfg(test)]
pub(crate) use magick::pretend_missing as pretend_magick_missing;

// ponytail: 8192 is supported by any recent GPU; viewing larger photos at 100% needs tiling
pub(crate) const MAX_SIDE: u32 = 8192;

/// Every vector image (SVG) is rasterised at this long side, whatever size it declares: a 24 px
/// icon and a 10000 px poster alike (the file's own size is in `svg_header`).
pub(crate) const SVG_SIDE: f32 = 2048.0;

const HEIF: &[&str] = &["heic", "heif", "hif", "avif"];
const SVG: &[&str] = &["svg", "svgz"];

/// Rare formats with a decoder written in Rust (`image-extras`, `psd`, `hayro-jpeg2000`, ours in
/// `light`): they come before ImageMagick, which stays the fallback.
const EXTRA: &[&str] = &[
    "psd", "ora", "pcx", "sgi", "rgb", "rgba", "bw", "wbmp", "xbm", "xpm", "otb", "dds", "icns",
    "jp2", "j2k", "j2c", "jpf", "jpx", "pfm",
];
const JPEG2000: &[&str] = &["jp2", "j2k", "j2c", "jpf", "jpx"];

/// Extensions of formats that `image` reads under another name: cursors are icons, MPO
/// (multi-picture) and JPS (stereo) start with an ordinary JPEG, which is the one shown, and
/// `.jpe` is a JPEG (`.jfif` `image` knows already).
pub(crate) fn image_alias(ext: &str) -> &str {
    match ext {
        "cur" => "ico",
        "mpo" | "jps" | "jpe" => "jpg",
        e => e,
    }
}

/// Formats handed directly to ImageMagick, checked for reading with `magick -list format`
/// (ImageMagick 7.1.2, 2026-10-19). Documents (PDF, EPS) and non-photographic formats excluded.
const MAGICK: &[&str] = &[
    "psb", "xcf", "ras", "sun", "pict", "pct", "miff", "mng", "jng", "dpx", "cin", "fits", "xwd",
    "pgx", "wpg", "viff", "vicar",
];

/// Sony RAW files that rawler reads (its ARW decoder: DSC-F828, DSC-R1) but leaves out of
/// `supported_extensions`: without them they were not even shown in the grid (#7).
const SONY_RAW: &[&str] = &["srf", "sr2"];

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Image,
    Jxl,
    Heif,
    Svg,
    Raw,
    Extra,
    Magick,
}

fn ext(name: &str) -> Option<String> {
    Some(name.rsplit_once('.')?.1.to_lowercase())
}

fn kind(name: &str) -> Option<Kind> {
    let ext = ext(name)?;
    let e = ext.as_str();
    Some(if e == "jxl" {
        Kind::Jxl
    } else if cfg!(feature = "heif") && HEIF.contains(&e) {
        Kind::Heif
    } else if SVG.contains(&e) {
        Kind::Svg
    } else if SONY_RAW.contains(&e) || rawler::decoders::supported_extensions().iter().any(|r| r.eq_ignore_ascii_case(e)) {
        Kind::Raw
    } else if image::ImageFormat::from_extension(image_alias(e)).is_some_and(|f| f.reading_enabled()) {
        Kind::Image
    } else if EXTRA.contains(&e) {
        Kind::Extra
    } else if cfg!(feature = "magick") && MAGICK.contains(&e) {
        Kind::Magick
    } else {
        return None;
    })
}

pub fn is_image(name: &str) -> bool {
    kind(name).is_some()
}

/// A vector image, rasterised at `SVG_SIDE`, by its extension.
pub fn is_svg(name: &str) -> bool {
    kind(name) == Some(Kind::Svg)
}

/// A camera's RAW photo, by its extension.
pub fn is_raw(name: &str) -> bool {
    kind(name) == Some(Kind::Raw)
}

/// Played with libmpv (`mpv.rs`). Not "ts": in a folder of code it is TypeScript.
const VIDEO: &[&str] = &["mp4", "m4v", "mov", "mkv", "webm", "avi", "wmv", "mpg", "mpeg", "mts", "m2ts", "3gp", "flv", "ogv", "insv", "lrv"];

pub fn is_video(name: &str) -> bool {
    ext(name).is_some_and(|e| VIDEO.contains(&e.as_str()))
}

/// Played with libmpv too, without a picture or with the cover inside the file (as made by
/// "Save the sound as a file", `audio_job`).
const AUDIO: &[&str] = &["m4a", "mp3", "opus", "ogg", "oga", "flac", "wav", "mka", "amr", "ac3", "eac3", "aac", "wma"];

pub fn is_audio(name: &str) -> bool {
    ext(name).is_some_and(|e| AUDIO.contains(&e.as_str()))
}

/// Played by libmpv in the viewer: videos and audio files.
pub fn is_played(name: &str) -> bool {
    is_video(name) || is_audio(name)
}

/// What the grid shows: images, videos, audio files, 3D models, CAD drawings, encrypted files, and
/// PDFs in a build with the `pdf` feature.
pub fn is_media(name: &str) -> bool {
    is_image(name) || is_played(name) || crate::model::is_model(name) || crate::cad::is_cad(name) || is_pdf(name) || is_encrypted(name)
}

/// A file encrypted with a password (`crypt`, #19): a lock in the grid, and never read there.
pub fn is_encrypted(name: &str) -> bool {
    ext(name).is_some_and(|e| e == "age")
}

/// A PDF, in a build with the `pdf` feature (#396): in the grid with or without the PDF engine
/// (without it, with no preview); otherwise never, and it stays hidden.
pub fn is_pdf(name: &str) -> bool {
    #[cfg(feature = "pdf")]
    return crate::pdf::pdf_name(name);
    #[cfg(not(feature = "pdf"))]
    {
        let _ = name;
        false
    }
}

/// Long side of a CAD drawing's picture in the viewer (~64 MB of texture); once the view stops,
/// the visible part is drawn again at the screen's size (`cad_view`).
pub const CAD_SIDE: u32 = 4096;

/// A 3D model drawn from the default view, `w`×`h`.
pub fn model_picture(bytes: &[u8], name: &str, w: u32, h: u32) -> std::result::Result<DynamicImage, String> {
    model_picture_with(bytes, name, w, h, &|_| None)
}

/// The same, reading the files next to the model (`model::Sibling`).
pub fn model_picture_with(bytes: &[u8], name: &str, w: u32, h: u32, sibling: crate::model::Sibling) -> std::result::Result<DynamicImage, String> {
    let mesh = crate::model::parse_with(bytes, name, sibling)?;
    Ok(mesh_picture(&mesh, w, h))
}

/// The model `mesh` drawn from the default view, `w`×`h`, opaque.
fn mesh_picture(mesh: &crate::model::Mesh, w: u32, h: u32) -> DynamicImage {
    DynamicImage::ImageRgb8(DynamicImage::ImageRgba8(crate::render3d::render(mesh, &Default::default(), w, h, 2)).into_rgb8())
}

/// As `decode_full_with`, with what was read differently from a 3D model's file
/// (`Mesh::warnings`, none for the other files), for Save as… (#179); the thumbnails say nothing.
pub fn decode_full_noted(bytes: &[u8], name: &str, sibling: crate::model::Sibling) -> std::result::Result<(DynamicImage, Vec<&'static str>), String> {
    if crate::model::is_model(name) {
        let mesh = crate::model::parse_with(bytes, name, sibling)?;
        return Ok((mesh_picture(&mesh, 1920, 1440), mesh.warnings));
    }
    Ok((decode_full_with(bytes, name, sibling)?, Vec::new()))
}

/// As `decode_full`, reading through `sibling` the files next to a 3D model (a glTF's `.bin`,
/// an OBJ's `.mtl`, VRML inlines) or a CAD drawing (its pictures). Also says of a picture that
/// was not decoded whether its file is damaged.
pub fn decode_full_with(bytes: &[u8], name: &str, sibling: crate::model::Sibling) -> std::result::Result<DynamicImage, Failed> {
    if crate::model::is_model(name) {
        return Ok(model_picture_with(bytes, name, 1920, 1440, sibling)?);
    }
    if crate::cad::is_cad(name) {
        return Ok(DynamicImage::ImageRgba8(cad_render(&crate::cad::read_model(bytes, name, sibling)?, CAD_SIDE, None)?));
    }
    decode_whole(bytes, name)
}

/// Recognises from the content the formats that `image` cannot identify by itself.
fn sniff(bytes: &[u8]) -> Option<Kind> {
    const HEIF_BRANDS: &[&[u8]] = &[b"heic", b"heix", b"hevc", b"heim", b"heis", b"mif1", b"msf1", b"avif", b"avis"];
    if bytes.get(4..8) == Some(b"ftyp") && bytes.get(8..12).is_some_and(|b| HEIF_BRANDS.contains(&b)) {
        Some(Kind::Heif)
    } else if is_cr3(bytes) {
        Some(Kind::Raw)
    } else if bytes.starts_with(&[0xFF, 0x0A]) || bytes.starts_with(b"\0\0\0\x0CJXL ") {
        Some(Kind::Jxl)
    } else if svg_content(bytes) {
        Some(Kind::Svg)
    } else {
        None
    }
}

/// An SVG under another name: a markup text (after a UTF-8 BOM and spaces, it starts with `<`)
/// whose first element within its first 8 KiB is `svg`. The XML declaration, comments and the
/// doctype are not elements; usvg then judges the rest.
fn svg_content(bytes: &[u8]) -> bool {
    let head = &bytes[..bytes.len().min(8192)];
    let head = head.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(head).trim_ascii_start();
    let element = head.windows(2).position(|w| w[0] == b'<' && w[1].is_ascii_alphabetic());
    head.starts_with(b"<") && element.is_some_and(|i| head[i + 1..].strip_prefix(b"svg").is_some_and(|r| r.first().is_some_and(|c| c.is_ascii_whitespace() || matches!(c, b'>' | b'/'))))
}

fn run(kind: Kind, bytes: &[u8], name: &str) -> Result<DynamicImage> {
    let img = match kind {
        Kind::Image => with_image(bytes, name),
        Kind::Jxl => jxl(bytes),
        Kind::Heif => heif(bytes),
        Kind::Svg => svg(bytes).map(|(img, _)| img),
        // A RAW rawler cannot read (a camera missing from its list, such as the Phase One P40+):
        // ImageMagick, told the format, develops it at full size where it has LibRaw. Read by its
        // content instead, as below, it gave only the small TIFF thumbnail inside (304×220, #7).
        // Not a Canon CR3 (`magick_door`), for which it is not said to be missing either.
        Kind::Raw => raw(bytes).or_else(|e| {
            let crop = e.to_string() == crate::raw_meta::RAF_CROP;
            let magick = if rows_missing(kind, bytes) { Err(e) } else { magick_after(e, bytes, ext(name).as_deref(), !is_cr3_name(name)) };
            magick.or_else(|e| crop.then(|| crate::raw_meta::preview(bytes)).flatten().ok_or(e))
        }),
        Kind::Extra => extra(bytes, name),
        Kind::Magick => magick(bytes, ext(name).as_deref()),
    }?;
    // Also from the readers that do not pass from `pixel_limit::checked`.
    crate::pixel_limit::some(img.width(), img.height())?;
    Ok(img)
}

/// Image for the viewer, scaled down only beyond the texture limit.
/// JPEGs go through libjpeg-turbo, ~18% faster than `image` (measured on UHD photos); the formats
/// it does not decode to RGB (CMYK) fall back to `image`. Its `source_size` is the picture's own
/// size, upright: before it was reduced, and for an SVG the size it declares (`own_size`).
/// A JPEG larger than that is read already reduced, down to the texture limit and not below it
/// (#177): the viewer showed it at that size anyway, and a JPEG of 96 megapixels took 1.47 GB in
/// the viewer, 0.37 GB once read reduced (measured on 20/11/2026, with the reduction of
/// `reduce.rs`); a lossless one, which cannot be reduced while read, is read whole.
pub fn decode(bytes: &[u8], name: &str) -> std::result::Result<ColorImage, String> {
    let name = &*crate::inside::real_name(bytes, name);
    let turbo = bytes.starts_with(&[0xFF, 0xD8, 0xFF]).then(|| jpeg_scaled_sized(bytes, MAX_SIDE).or_else(|_| jpeg_scaled_sized(bytes, u32::MAX)).ok()).flatten();
    let (img, own) = match turbo {
        Some((img, own)) => (img, Some(own)),
        // Its own size from the reading that draws it, not from another one.
        None if is_svg(name) => match svg(bytes) {
            Ok((img, own)) => (img, Some(own)),
            Err(e) => (otherwise(Kind::Svg, Err(e), bytes, name)?, None),
        },
        None => (decode_any(bytes, name)?, None),
    };
    let [w, h] = own.unwrap_or([img.width(), img.height()]);
    Ok(to_color_image(fit_texture(img)).with_source_size(eframe::egui::vec2(w as f32, h as f32)))
}

/// `img`, reduced when it is larger than a texture, without a copy of it in floats (`reduce`).
fn fit_texture(img: DynamicImage) -> DynamicImage {
    if img.width().max(img.height()) > MAX_SIDE { DynamicImage::ImageRgba8(crate::reduce::fit(&img, MAX_SIDE)) } else { img }
}

/// The own size of a picture `decode` made, when it is not the size it is shown at (a picture
/// larger than the texture limit, an SVG): what the status bar says, as the metadata panel.
pub fn own_size(image: &ColorImage) -> Option<[u32; 2]> {
    let own = [image.source_size().x.round() as u32, image.source_size().y.round() as u32];
    (own != [image.resolution()[0] as u32, image.resolution()[1] as u32]).then_some(own)
}

/// Thumbnail for the grid, long side at most `side`.
/// JPEGs are decoded already scaled down (down to 1/8): measured on UHD photos, full decoding
/// was 80% of the time.
// ponytail: other formats are decoded in full; embedded previews of RAW and HEIC when needed
pub fn thumbnail(bytes: &[u8], name: &str, side: u32) -> std::result::Result<DynamicImage, String> {
    thumbnail_sized(bytes, name, side).map(|(img, _)| img)
}

/// As `thumbnail`, with the picture's own size (upright) when it was decoded whole to make it: a
/// rare format whose header `header` cannot read (an SGI, a PCX…) has it only from there (#139).
pub fn thumbnail_sized(bytes: &[u8], name: &str, side: u32) -> std::result::Result<(DynamicImage, Option<[u32; 2]>), String> {
    if crate::model::is_model(name) {
        return model_picture(bytes, name, side, side * 3 / 4).map(|img| (img, None));
    }
    if crate::cad::is_cad(name) {
        return cad_picture(bytes, name, side).map(|img| (img, None));
    }
    // Lossless JPEGs cannot be scaled while decoded: at full size instead.
    let small = bytes.starts_with(&[0xFF, 0xD8, 0xFF]).then(|| jpeg_scaled(bytes, side).or_else(|_| jpeg_scaled(bytes, u32::MAX)).ok()).flatten();
    let (mut img, whole) = match small {
        Some(img) => (img, false),
        None => (decode_any(bytes, name)?, true),
    };
    let own = whole.then(|| [img.width(), img.height()]);
    if img.width().max(img.height()) > side {
        img = img.thumbnail(side, side);
    }
    Ok((img, own))
}

/// For showing an image already decoded: scaled down only beyond the texture limit, as `decode`.
pub fn preview(img: &DynamicImage) -> ColorImage {
    if img.width().max(img.height()) > MAX_SIDE {
        return to_color_image(DynamicImage::ImageRgba8(crate::reduce::fit(img, MAX_SIDE)));
    }
    // From the picture's own pixels, not a copy of it (audit 3.11).
    let size = [img.width() as usize, img.height() as usize];
    match img {
        DynamicImage::ImageRgb8(rgb) => ColorImage::from_rgb(size, rgb.as_raw()),
        DynamicImage::ImageRgba8(rgba) => ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()),
        img => ColorImage::from_rgba_unmultiplied(size, img.to_rgba8().as_raw()),
    }
}

/// Whole image, at full size and upright: for saving in another format. Like `decode`, as a file
/// of its real format (a RAW called ".jpg" is developed, #440).
pub fn decode_full(bytes: &[u8], name: &str) -> std::result::Result<DynamicImage, String> {
    Ok(decode_whole(bytes, name)?)
}

fn decode_whole(bytes: &[u8], name: &str) -> std::result::Result<DynamicImage, Failed> {
    let name = &*crate::inside::real_name(bytes, name);
    // A lossless JPEG: only libjpeg-turbo reads it (the viewer uses it first).
    decode_any(bytes, name).or_else(|e| if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) { jpeg_scaled(bytes, u32::MAX).map_err(|_| e) } else { Err(e) })
}

fn decode_any(bytes: &[u8], name: &str) -> std::result::Result<DynamicImage, Failed> {
    if crate::model::is_model(name) {
        return Ok(model_picture(bytes, name, 1920, 1440)?);
    }
    if crate::cad::is_cad(name) {
        return Ok(cad_picture(bytes, name, CAD_SIDE)?);
    }
    let kind = kind(name).unwrap_or(Kind::Image);
    otherwise(kind, run(kind, bytes, name), bytes, name)
}

/// The picture `first` of the file `bytes`, read as the `kind` its name says; if it could not be, read
/// by its content.
fn otherwise(kind: Kind, first: Result<DynamicImage>, bytes: &[u8], name: &str) -> std::result::Result<DynamicImage, Failed> {
    // Wrong extension (e.g. an iPhone HEIC saved as .jpg): look at the content, then try
    // ImageMagick. The error shown is still the one from the decoder chosen by the extension (or,
    // for a format only ImageMagick reads, that it is missing: `magick_after`).
    // A picture too large, or a RAW refused, is not handed to the next decoder (`last_word`).
    let img = first
        // Neither HEIF nor JPEG XL inside: `image` recognises the rest from the content (a PNG named
        // .heic failed in builds without ImageMagick to fall back on).
        .or_else(|e| match sniff(bytes).unwrap_or(Kind::Image) {
            _ if last_word(&*e) => Err(e),
            k if k != kind => run(k, bytes, name).map_err(|_| e),
            _ => Err(e),
        })
        .or_else(|e| if rows_missing(kind, bytes) { Err(e) } else { magick_after(e, bytes, None, false) })
        .map_err(|e| Failed::of(&*e, bytes))?;
    Ok(img)
}

/// Is `bytes`, read as the `kind` its name says, a TIFF whose rows are not in the file? ImageMagick
/// asks for the memory of the whole picture before it says so. Not a camera's RAW photo: its first
/// picture is only a small one.
fn rows_missing(kind: Kind, bytes: &[u8]) -> bool {
    crate::tiff_file::rewrite::rows_outside(bytes) && (kind != Kind::Raw || !crate::inside::raw_tiff(bytes))
}

/// An error after which no other reader is tried: a picture too large, or a RAW refused for what it
/// declares (`refused_raw`; D532).
fn last_word(e: &(dyn Error + Send + Sync)) -> bool {
    crate::pixel_limit::is_too_large(&e.to_string()) || refused_raw(e)
}

/// Is `e` that of a RAW refused for what it declares (`raw`)?
fn refused_raw(e: &(dyn Error + Send + Sync)) -> bool {
    e.to_string().starts_with(crate::fault::JOB_UNREADABLE)
}

/// Without an RGBA copy in between: on a UHD photo the copy took as long as a third of the decoding.
pub fn to_color_image(img: DynamicImage) -> ColorImage {
    let size = [img.width() as usize, img.height() as usize];
    match img {
        DynamicImage::ImageRgb8(rgb) => ColorImage::from_rgb(size, rgb.as_raw()),
        img => ColorImage::from_rgba_unmultiplied(size, img.into_rgba8().as_raw()),
    }
}

/// Decodes applying the EXIF orientation.
fn oriented(mut decoder: impl ImageDecoder) -> Result<DynamicImage> {
    let orientation = exif_orientation(&mut decoder)?;
    let mut img = whole(decoder)?;
    img.apply_orientation(orientation);
    Ok(img)
}

/// The orientation the EXIF of a picture asks for, also where it has the start of a JPEG's segment
/// before it, as some programs write it in a WebP or a PNG: `image` reads none there.
fn exif_orientation(decoder: &mut impl ImageDecoder) -> image::ImageResult<image::metadata::Orientation> {
    let read = decoder.orientation()?;
    let exif = decoder.exif_metadata().ok().flatten();
    let inner = exif.as_deref().and_then(|e| e.strip_prefix(b"Exif\0\0"));
    Ok(inner.and_then(image::metadata::Orientation::from_exif_chunk).unwrap_or(read))
}

/// The picture of a decoder, once its declared size is within the ceiling (`pixel_limit`).
fn whole(mut decoder: impl ImageDecoder) -> Result<DynamicImage> {
    crate::pixel_limit::checked(&mut decoder)?;
    Ok(DynamicImage::from_decoder(decoder)?)
}

fn with_image(bytes: &[u8], name: &str) -> Result<DynamicImage> {
    let mut reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
    // Formats without a signature (TGA): the extension counts.
    if reader.format().is_none()
        && let Some(f) = ext(name).and_then(|e| image::ImageFormat::from_extension(image_alias(&e)))
    {
        reader.set_format(f);
    }
    let format = reader.format();
    let mut decoder = reader.into_decoder()?;
    if format == Some(image::ImageFormat::Tiff) && crate::tiff_file::rewrite::rows_outside(bytes) {
        // What the reader says at the first row that is not there, before the memory of the whole
        // picture is asked for.
        crate::pixel_limit::checked(&mut decoder)?;
        return Err(image::ImageError::IoError(std::io::Error::new(std::io::ErrorKind::UnexpectedEof, "failed to fill whole buffer")).into());
    }
    Ok(light::of(tiff_alpha::apart(oriented(decoder)?, bytes), format))
}

/// JPEG decoded with libjpeg-turbo at the smallest scale (from 1/8 up) whose long side is
/// still ≥ `side`, never above its own size. CMYK and the like fail and fall back to normal
/// decoding.
fn jpeg_scaled(bytes: &[u8], side: u32) -> Result<DynamicImage> {
    jpeg_scaled_sized(bytes, side).map(|(img, _)| img)
}

/// `jpeg_scaled`, with the picture's own size, upright.
fn jpeg_scaled_sized(bytes: &[u8], side: u32) -> Result<(DynamicImage, [u32; 2])> {
    let mut dec = turbojpeg::Decompressor::new()?;
    // Defence against progressive JPEGs crafted to stall the decoder (files from FTP, phones, cloud).
    dec.set_scan_limit(500)?;
    let header = dec.read_header(bytes)?;
    // The declared size, also when decoded smaller: libjpeg-turbo still reads every block.
    crate::pixel_limit::check(header.width as u64, header.height as u64)?;
    let factor = jpeg_factor(header.width.max(header.height), side);
    dec.set_scaling_factor(factor)?;
    let size = header.scaled(factor);
    let mut out = turbojpeg::Image {
        pixels: vec![0; size.width * size.height * 3],
        width: size.width,
        pitch: size.width * 3,
        height: size.height,
        format: turbojpeg::PixelFormat::RGB,
    };
    dec.decompress(bytes, out.as_deref_mut())?;
    let rgb = image::RgbImage::from_raw(size.width as u32, size.height as u32, out.pixels).ok_or("JPEG: buffer")?;
    let mut img = DynamicImage::ImageRgb8(rgb);
    // libjpeg-turbo does not read EXIF: the orientation comes from `image`, which parses only the headers.
    let mut own = [header.width as u32, header.height as u32];
    if let Ok(o) = image::codecs::jpeg::JpegDecoder::new(Cursor::new(bytes)).and_then(|mut d| d.orientation()) {
        img.apply_orientation(o);
        if quarter(o) {
            own.reverse();
        }
    }
    Ok((img, own))
}

/// The smallest scale libjpeg-turbo reads a JPEG whose long side is `long` at (from 1/8 up) for
/// a long side still ≥ `side`, at most 1: libjpeg-turbo can also enlarge (up to 2/1), which made
/// the thumbnails of small JPEGs softer than those of the same pictures in PNG (#220).
pub(crate) fn jpeg_factor(long: usize, side: u32) -> turbojpeg::ScalingFactor {
    let mut factors = turbojpeg::Decompressor::supported_scaling_factors();
    factors.retain(|f| f.num() <= f.denom());
    factors.sort_by_key(|f| f.num() * 1000 / f.denom());
    factors.into_iter().find(|f| f.scale(long) >= side as usize).unwrap_or(turbojpeg::ScalingFactor::ONE)
}

/// Turned by its own header alone, as its decoder gives it: the EXIF beside it says the same thing again, and
/// was applied too when it came before the picture (JXLGIR).
fn jxl(bytes: &[u8]) -> Result<DynamicImage> {
    whole(jxl_oxide::integration::JxlDecoder::new(Cursor::new(bytes))?)
}

/// What a file's header says, for the metadata panel.
pub struct Header {
    pub format: String,
    /// Stored size, before the EXIF orientation turns it.
    pub size: [u32; 2],
    /// `None` when the file does not say it (a vector drawing).
    pub color: Option<Color>,
}

pub struct Color {
    pub rgb: bool,
    pub alpha: bool,
    /// Bits per channel.
    pub bits: u16,
}

impl From<image::ColorType> for Color {
    fn from(c: image::ColorType) -> Self {
        Color { rgb: c.has_color(), alpha: c.has_alpha(), bits: c.bits_per_pixel() / u16::from(c.channel_count()) }
    }
}

/// Format, stored size and colour of an image, from its header (nothing decoded, nothing
/// developed): for the metadata panel, also when the file has no EXIF. `None` for the formats
/// read only by ImageMagick and the other rare decoders.
pub fn header(bytes: &[u8], name: &str) -> Option<Header> {
    let ext = ext(name).unwrap_or_default();
    let found = |format: &str, size: (u32, u32), color: image::ColorType| Header { format: format.into(), size: size.into(), color: Some(color.into()) };
    match kind(name) {
        Some(Kind::Raw) => return crate::raw_meta::header(bytes),
        Some(Kind::Svg) => return svg_header(bytes),
        _ if ext == "psd" || ext == "psb" => return crate::psd::header(bytes),
        _ => {}
    }
    if ext == "jxl" {
        let d = jxl_oxide::integration::JxlDecoder::new(Cursor::new(bytes)).ok()?;
        return Some(found("JPEG XL", d.dimensions(), d.color_type()));
    }
    #[cfg(feature = "heif")]
    if HEIF.contains(&ext.as_str()) {
        let ctx = libheif_rs::HeifContext::read_from_bytes(bytes).ok()?;
        let h = ctx.primary_image_handle().ok()?;
        let deep = h.luma_bits_per_pixel() > 8;
        let color = match (h.has_alpha_channel(), deep) {
            (false, false) => image::ColorType::Rgb8,
            (true, false) => image::ColorType::Rgba8,
            (false, true) => image::ColorType::Rgb16,
            (true, true) => image::ColorType::Rgba16,
        };
        return Some(found(&ext.to_uppercase(), (h.width(), h.height()), color));
    }
    let reader = image::ImageReader::new(Cursor::new(bytes)).with_guessed_format().ok()?;
    let format = reader.format()?;
    let d = reader.into_decoder().ok()?;
    let name = match format {
        image::ImageFormat::Jpeg => "JPEG".to_string(),
        image::ImageFormat::OpenExr => "OpenEXR".to_string(),
        f => format!("{f:?}").to_uppercase(),
    };
    Some(found(&name, d.dimensions(), d.color_type()))
}

/// An SVG's own size (its `width` and `height`, else its `viewBox`), parsed without the system
/// fonts: the size does not depend on them. Shown rasterised at `SVG_SIDE`, but that is not the file's.
fn svg_header(bytes: &[u8]) -> Option<Header> {
    let tree = svg_tree(bytes, usvg_plain()).ok()?;
    Some(Header { format: "SVG".into(), size: svg_own(&tree), color: None })
}

/// HEIC and AVIF. libheif applies the container's rotations and mirroring by itself.
#[cfg(feature = "heif")]
fn heif(bytes: &[u8]) -> Result<DynamicImage> {
    use libheif_rs::{ColorSpace, HeifContext, LibHeif, RgbChroma};
    let ctx = HeifContext::read_from_bytes(bytes)?;
    let handle = ctx.primary_image_handle()?;
    crate::pixel_limit::check(handle.width().into(), handle.height().into())?;
    let image = LibHeif::new().decode(&handle, ColorSpace::Rgb(RgbChroma::Rgba), None)?;
    let plane = image.planes().interleaved.ok_or("HEIF without an RGBA plane")?;
    let (w, h, stride) = (plane.width, plane.height, plane.stride);
    let row = w as usize * 4;
    let data = plane.data.chunks(stride).take(h as usize).flat_map(|r| &r[..row]).copied().collect();
    Ok(DynamicImage::ImageRgba8(RgbaImage::from_raw(w, h, data).ok_or("HEIF: inconsistent dimensions")?))
}

/// An SVG drawn at `SVG_SIDE`, with the size it declares: a file's, looked at by `svg_strokes`.
fn svg(bytes: &[u8]) -> Result<(DynamicImage, [u32; 2])> {
    svg_within(bytes, SVG_SIDE, usvg_options(), svg_layers::LAYERS_MOST, true)
}

/// A CAD drawing (`cad`) as a picture whose long side is `side`.
pub fn cad_picture(bytes: &[u8], name: &str, side: u32) -> std::result::Result<DynamicImage, String> {
    Ok(DynamicImage::ImageRgba8(cad_render(&crate::cad::read_model(bytes, name, &crate::cad_image::none)?, side, None)?))
}

/// The drawing as a picture whose long side is `side` pixels, or only its part `region`
/// (x, y, width, height in those pixels) drawn at `out` pixels: lines stay 1 pixel wide and
/// texts as sharp as the screen, at any zoom. Its errors as those of `cad::read`: ours.
pub fn cad_render(d: &crate::cad::Drawing, side: u32, region: Option<([f32; 4], [u32; 2])>) -> std::result::Result<RgbaImage, String> {
    // The words of the SVG library to the log: numbers of the file no picture can have (ERR2D).
    let not_drawn = |e: String| {
        log!("drawing not drawn: {e}");
        crate::occt_engine::unreadable()
    };
    let Some(([x, y, w, h], [ow, oh])) = region else {
        let img = svg_sized(d.svg(side, 1.0)?.as_bytes(), side as f32, crate::cad_svg::options()).map_err(|e| not_drawn(e.to_string()))?;
        return Ok(img.0.into_rgba8());
    };
    let (sx, sy) = (ow as f32 / w.max(f32::MIN_POSITIVE), oh as f32 / h.max(f32::MIN_POSITIVE));
    let tree = usvg::Tree::from_data(d.svg_part(side, 1.0 / sx, Some([x, y, w, h].map(f64::from)))?.as_bytes(), &crate::cad_svg::options()).map_err(|e| not_drawn(e.to_string()))?;
    let mut pixmap = tiny_skia::Pixmap::new(ow.max(1), oh.max(1)).ok_or_else(|| not_drawn(format!("a part of {ow} x {oh} pixels")))?;
    resvg::render(&tree, tiny_skia::Transform::from_row(sx, 0.0, 0.0, sy, -x * sx, -y * sy), &mut pixmap.as_mut());
    Ok(pixmap_rgba(&pixmap))
}

/// The pixels of a pixmap in RGBA, unmultiplied (tiny-skia keeps them premultiplied by alpha).
pub(crate) fn pixmap_rgba(pixmap: &tiny_skia::Pixmap) -> RgbaImage {
    let data = pixmap.pixels().iter().flat_map(|p| {
        let c = p.demultiply();
        [c.red(), c.green(), c.blue(), c.alpha()]
    });
    RgbaImage::from_raw(pixmap.width(), pixmap.height(), data.collect()).unwrap_or_default()
}

/// An SVG we wrote ourselves, a CAD drawing (`cad_svg`): lines, texts without a stroke and
/// pictures, inside the picture, with dashes no finer than four times their stroke. Not looked
/// at by `svg_strokes`, whose count of the dashes would refuse a large drawing, and drawn at
/// `side` however much it paints.
fn svg_sized(bytes: &[u8], side: f32, options: usvg::Options<'static>) -> Result<(DynamicImage, [u32; 2])> {
    svg_within(bytes, side, options, svg_layers::Layers { painted: u64::MAX, ..svg_layers::LAYERS_MOST }, false)
}

/// The size `tree` declares, in whole pixels.
fn svg_own(tree: &usvg::Tree) -> [u32; 2] {
    [tree.size().width().round() as u32, tree.size().height().round() as u32]
}

/// The SVG `bytes`, with its own size (`svg_own`), drawn at `side`, or smaller when at `side` the layers resvg makes to draw it
/// would take more than `most` (DS2N, Piero 19/12: drawn smaller, not refused). Refused only when
/// they would at any size tried (`svg_layers::fit`), or when tiny-skia cannot draw it
/// (`svg_strokes`, for a `file`, not for what we wrote ourselves), a file made for that.
fn svg_within(bytes: &[u8], side: f32, options: usvg::Options<'static>, most: svg_layers::Layers, file: bool) -> Result<(DynamicImage, [u32; 2])> {
    let tree = svg_tree(bytes, options)?;
    let size = tree.size();
    let whole = side / size.width().max(size.height());
    // Before `svg_layers::fit`: the boxes it asks usvg for are made from the outlines of the
    // strokes (E.40).
    if file {
        svg_strokes::drawable(&tree, whole)?;
    }
    let scale = svg_layers::fit(&tree, whole, most).ok_or_else(|| format!("{}\u{1}", crate::model_limit::MEMORY))?;
    // Drawn smaller, its dashes are finer: looked at again.
    if file && scale != whole {
        svg_strokes::drawable(&tree, scale)?;
    }
    let (w, h) = ((size.width() * scale).ceil() as u32, (size.height() * scale).ceil() as u32);
    let mut pixmap = tiny_skia::Pixmap::new(w, h).ok_or("SVG: invalid dimensions")?;
    resvg::render(&tree, tiny_skia::Transform::from_scale(scale, scale), &mut pixmap.as_mut());
    Ok((DynamicImage::ImageRgba8(pixmap_rgba(&pixmap)), svg_own(&tree)))
}

#[cfg(test)]
thread_local! {
    /// Calls of `usvg_options` on this thread: the first loads every font of the system, which the
    /// editor's frame must not wait for (audit 5.14).
    pub static FONTS_ASKED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The fonts of the system, loaded by the first `usvg_options`.
static FONTS: OnceLock<Arc<usvg::fontdb::Database>> = OnceLock::new();

/// The fonts are loaded: `usvg_options` takes no time now (the editor loads them aside, audit 5.14).
pub(crate) fn fonts_loaded() -> bool {
    FONTS.get().is_some()
}

pub(crate) fn usvg_options() -> usvg::Options<'static> {
    #[cfg(test)]
    FONTS_ASKED.with(|n| n.set(n.get() + 1));
    // Loading the system fonts is expensive: only once for the whole session.
    let fontdb = FONTS.get_or_init(|| {
        let mut db = usvg::fontdb::Database::new();
        db.load_system_fonts();
        // "sans-serif" means Arial to fontdb, missing on many Linux systems: then text
        // in that family (CAD drawings, many SVGs) was not drawn at all.
        let have = |name: &str| db.faces().any(|f| f.families.iter().any(|(n, _)| n == name));
        if let Some(family) = ["Arial", "Liberation Sans", "DejaVu Sans", "Noto Sans", "Adwaita Sans", "Cantarell", "Segoe UI"].into_iter().find(|f| have(f)) {
            db.set_sans_serif_family(family);
        }
        Arc::new(db)
    });
    let font_resolver = usvg::FontResolver { select_font: usvg::FontResolver::default_font_selector(), select_fallback: Box::new(svg_fallback::fallback) };
    usvg::Options { fontdb: fontdb.clone(), font_resolver, ..usvg_plain() }
}

/// usvg's options without the system fonts, for SVGs that use none (icons, sizes), and with only
/// the pictures inside an SVG (`svg_limit::own_pictures`). Every SVG the program
/// reads goes through these or `usvg_options`.
pub(crate) fn usvg_plain() -> usvg::Options<'static> {
    usvg::Options { image_href_resolver: svg_limit::own_pictures(), ..Default::default() }
}

/// The families of the installed fonts, by name, each once: the editor's choice of font.
pub(crate) fn font_families() -> Arc<Vec<String>> {
    static FAMILIES: OnceLock<Arc<Vec<String>>> = OnceLock::new();
    FAMILIES
        .get_or_init(|| {
            let options = usvg_options();
            let mut names: Vec<String> = options.fontdb.faces().filter_map(|f| f.families.first().map(|(n, _)| n.clone())).collect();
            names.sort_by_key(|n| n.to_lowercase());
            names.dedup();
            Arc::new(names)
        })
        .clone()
}

/// App icon (`assets/eyecansee.svg`, the same as on Linux) in RGBA, `side`×`side`. Without the
/// system fonts, which the icon does not use: at startup they would cost time.
pub fn app_icon(side: u32) -> Option<RgbaImage> {
    let tree = usvg::Tree::from_data(crate::test_copy::ICON_SVG, &usvg_plain()).ok()?;
    let scale = side as f32 / tree.size().width().max(tree.size().height());
    let mut pixmap = tiny_skia::Pixmap::new(side, side)?;
    resvg::render(&tree, tiny_skia::Transform::from_scale(scale, scale), &mut pixmap.as_mut());
    Some(pixmap_rgba(&pixmap))
}

/// RAW: the sensor's data developed (rawler 0.8.0 gives no format's own full-size picture:
/// `full_image` is there for one that will).
fn raw(bytes: &[u8]) -> Result<DynamicImage> {
    let src = RawSource::new_from_slice(bytes);
    let decoder = crate::raw_meta::raw_decoder(&src).map_err(|e| match e {
        rawler::RawlerError::DecoderFailed(why) if why == crate::raw_meta::COUNTS => {
            log!("decode: RAW: {why}");
            Box::from(crate::fault::said(crate::fault::JOB_UNREADABLE, ""))
        }
        e => Box::<dyn Error + Send + Sync>::from(e),
    })?;
    crate::raw_meta::tiff_size(decoder.as_ref(), &src, bytes)?;
    let params = RawDecodeParams::default();
    let mut img = match decoder.full_image(&src, &params) {
        Ok(Some(img)) => img,
        _ => {
            crate::raw_size::dng(decoder.as_ref(), &src, bytes)?;
            let raw = decoder.raw_image(&src, &params, false)?;
            let img = RawDevelop::default().develop_intermediate(&raw)?.to_dynamic_image().ok_or("RAW: development failed")?;
            or_preview(img, || decoder.preview_image(&src, &params).ok().flatten())
        }
    };
    if let Some(o) = crate::raw_meta::orientation_of(decoder.as_ref(), &src, bytes) {
        img.apply_orientation(o);
    }
    Ok(img)
}

/// `img`, a RAW developed, or the camera's `preview` when it came out of a single colour: rawler 0.8.0
/// develops the DNGs of Samsung Galaxy phones (linear DNG with restart markers and black levels
/// repeated per pixel: dnglab #805, #810) into a plain white image, and their preview is full size.
/// Asked for only then: it is a picture more to decode.
fn or_preview(img: DynamicImage, preview: impl FnOnce() -> Option<DynamicImage>) -> DynamicImage {
    let px = img.as_bytes().len() / (img.width() as usize * img.height() as usize).max(1);
    let flat = px > 0 && img.as_bytes().chunks_exact(px).all(|p| p == &img.as_bytes()[..px]);
    if flat { preview().unwrap_or(img) } else { img }
}

fn extra(bytes: &[u8], name: &str) -> Result<DynamicImage> {
    use image_extras::*;
    let e = ext(name).unwrap_or_default();
    let r = Cursor::new(bytes);
    Ok(match e.as_str() {
        "psd" => {
            // The composite image saved by Photoshop ("maximize compatibility"), not the layers.
            // Without that option the composite can be blank (all white, with the only layer
            // marked hidden: Regeneration.psd, 2016): then the layers are merged, all of them if
            // none is visible. The result matched ImageMagick's pixel for pixel.
            // `psd` 0.3.5 panics on what it does not support (e.g. ZIP-compressed layers, some
            // channel layouts): an error instead, and ImageMagick takes over. 16-bit
            // files are refused up front: `psd` halves only the red channel and overflows its
            // buffer with the others (issue #1; psd #57, fixed only in the open PR #67).
            if let Some(h) = crate::psd::header(bytes) {
                crate::pixel_limit::check(h.size[0].into(), h.size[1].into())?;
            }
            let (w, h, rgba) = std::panic::catch_unwind(|| -> Result<_> {
                let p = psd::Psd::from_bytes(bytes)?;
                if p.depth() != psd::PsdDepth::Eight {
                    return Err(format!("PSD: {}-bit, only 8-bit is supported", p.depth() as u8).into());
                }
                let mut rgba = p.rgba();
                if !p.layers().is_empty() && rgba.chunks(4).all(|c| c == &rgba[..4]) {
                    let any_visible = p.layers().iter().any(|l| l.visible());
                    if let Ok(merged) = p.flatten_layers_rgba(&|(_, l)| l.visible() || !any_visible) {
                        rgba = merged;
                    }
                }
                Ok((p.width(), p.height(), rgba))
            })
            .map_err(|_| "PSD: unsupported variant")??;
            DynamicImage::ImageRgba8(RgbaImage::from_raw(w, h, rgba).ok_or("PSD: buffer")?)
        }
        e if JPEG2000.contains(&e) => jp2::decode(bytes)?,
        "pfm" => light::of_pfm(bytes)?,
        // These limits bound only the PNG's own buffers, a row at a time: the picture is `whole`'s.
        "ora" => whole(ora::OpenRasterDecoder::with_limits(r, image::Limits::default())?)?,
        "pcx" => whole(pcx::PCXDecoder::new(r)?)?,
        "sgi" | "rgb" | "rgba" | "bw" => whole(sgi::SgiDecoder::new(r)?)?,
        "wbmp" => whole(wbmp::WbmpDecoder::new(r)?)?,
        "xbm" => whole(xbm::XbmDecoder::new(r)?)?,
        "xpm" => whole(xpm::XpmDecoder::new(r)?)?,
        "otb" => whole(otb::OtbDecoder::new(r)?)?,
        "dds" => whole(dds::DdsDecoder::new(r)?)?,
        "icns" => whole(icns::IcnsDecoder::new(r)?)?,
        _ => return Err(format!("{e}: no decoder").into()),
    })
}

// Builds without libheif (feature `heif`): HEIF and AVIF stay out of the list and a file recognised
// from its content gives this error.
#[cfg(not(feature = "heif"))]
fn heif(_: &[u8]) -> Result<DynamicImage> {
    Err("HEIF/AVIF: not included in this build".into())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The camera's preview is decoded only for a RAW that came out of a single colour.
    #[test]
    fn preview_only_for_a_flat_raw() {
        let mut img = DynamicImage::new_rgb8(4, 2);
        assert_eq!(or_preview(img.clone(), || Some(DynamicImage::new_rgb8(9, 9))).width(), 9);
        assert_eq!(or_preview(img.clone(), || None).width(), 4);
        img.as_mut_rgb8().unwrap().put_pixel(3, 1, image::Rgb([1, 2, 3]));
        let mut asked = false;
        let kept = or_preview(img, || {
            asked = true;
            None
        });
        assert!(!asked && kept.width() == 4);
    }

    /// A MIFF written by ImageMagick from a JPEG with EXIF and an sRGB profile: both come back.
    #[cfg(feature = "magick")]
    #[test]
    fn magick_profiles() {
        use image::ImageEncoder;
        let field = exif::Field { tag: exif::Tag::Make, ifd_num: exif::In::PRIMARY, value: exif::Value::Ascii(vec![b"Maker".to_vec()]) };
        let exif = crate::meta::write_exif(&[field], true).unwrap();
        let icc = include_bytes!("../assets/icc/sRGB-v2-micro.icc").to_vec();
        let mut jpeg = Vec::new();
        let mut e = image::codecs::jpeg::JpegEncoder::new(&mut jpeg);
        e.set_exif_metadata(exif).unwrap();
        e.set_icc_profile(icc.clone()).unwrap();
        e.write_image(&[200; 8 * 6 * 3], 8, 6, image::ExtendedColorType::Rgb8).unwrap();
        magick_init().unwrap();
        let wand = magick_rust::MagickWand::new();
        wand.read_image_blob(&jpeg).unwrap();
        let miff = wand.write_image_blob("miff").unwrap();
        let m = magick_meta(&miff);
        assert_eq!(m.icc, Some(icc));
        let read = exif::Reader::new().read_raw(m.exif.unwrap()).unwrap();
        assert!(read.get_field(exif::Tag::Make, exif::In::PRIMARY).is_some());
        assert!(is_magick("a.miff") && !is_magick("a.jpg"));
    }

    /// libjpeg-turbo cannot scale a lossless JPEG down: the thumbnail failed (an exclamation
    /// mark in the grid) while the viewer, at full size, opened it. `image` does not read it at
    /// all: converting it failed too.
    #[test]
    fn lossless_jpeg_thumbnail() {
        let img = DynamicImage::ImageRgb8(image::RgbImage::from_fn(640, 480, |x, y| image::Rgb([x as u8, y as u8, 7])));
        let o = crate::encode::Options { format: crate::encode::Format::Jpeg, jpeg_lossless: true, ..Default::default() };
        let bytes = crate::encode::Original::with_meta(img, &[]).encode(&o).unwrap();
        let thumb = thumbnail(&bytes, "x.jpg", 64).unwrap();
        assert_eq!((thumb.width(), thumb.height()), (64, 48));
        // And whole, for converting it (it failed in "Convert and resize").
        let whole = decode_full(&bytes, "x.jpg").unwrap();
        assert_eq!((whole.width(), whole.height()), (640, 480));
    }

    /// A 16-bit PSD: `psd` 0.3.5 overflows its buffer on it (issue #1), so it is refused before
    /// that and the fallback takes over. The same file at 8 bit decodes.
    #[test]
    fn psd_depth() {
        // 2x2 RGB, no layers, raw channels: red 10, green 20, blue 30.
        fn psd(depth: u16) -> Vec<u8> {
            let mut out = b"8BPS\0\x01\0\0\0\0\0\0\0\x03\0\0\0\x02\0\0\0\x02".to_vec();
            out.extend(depth.to_be_bytes());
            out.extend([0, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
            for v in [10u8, 20, 30] {
                for _ in 0..4 {
                    out.extend(if depth == 16 { vec![v, 0] } else { vec![v] });
                }
            }
            out
        }
        let e = extra(&psd(16), "x.psd").unwrap_err().to_string();
        assert!(e.contains("16-bit"), "{e}");
        let img = extra(&psd(8), "x.psd").unwrap();
        assert_eq!((img.width(), img.height()), (2, 2));
        // The metadata panel reads the same from the header alone.
        let h = header(&psd(16), "x.psd").unwrap();
        let c = h.color.unwrap();
        assert_eq!((h.format.as_str(), h.size, c.rgb, c.alpha, c.bits), ("PSD", [2, 2], true, false, 16));
        assert_eq!(img.to_rgba8().get_pixel(1, 1), &image::Rgba([10, 20, 30, 255]));
        #[cfg(feature = "magick")]
        assert_eq!(decode_any(&psd(16), "x.psd").unwrap().to_rgba8().get_pixel(1, 1), &image::Rgba([10, 20, 30, 255]));
    }

    /// A picture beyond the texture limit is shown reduced and says its own size (the status bar
    /// showed the reduced one). A small one is shown as it is.
    #[test]
    fn own_size_of_reduced() {
        let png = |w, h| {
            let mut v = Vec::new();
            image::DynamicImage::ImageRgb8(image::RgbImage::new(w, h)).write_to(&mut std::io::Cursor::new(&mut v), image::ImageFormat::Png).unwrap();
            v
        };
        let big = decode(&png(8200, 4), "big.png").unwrap();
        assert_eq!(big.resolution()[0], 8192);
        assert_eq!(own_size(&big), Some([8200, 4]));
        assert_eq!(own_size(&decode(&png(30, 20), "small.png").unwrap()), None);
    }

    /// A JPEG beyond the texture limit is read reduced, not below the limit (#177): the viewer
    /// shows the same pixels as when it was read whole and reduced after, to a level or two, and
    /// says its own size, upright when the EXIF turns it. A lossless one, which libjpeg-turbo
    /// cannot read reduced, is read whole.
    #[test]
    fn viewer_jpeg_read_reduced() {
        let (w, h) = (12000, 800);
        let img = image::RgbImage::from_fn(w, h, |x, y| image::Rgb([(x / 47 % 256) as u8, (y % 256) as u8, if (x / 300 + y / 100) % 2 == 0 { 230 } else { 20 }]));
        let pixels = turbojpeg::Image { pixels: img.as_raw().as_slice(), width: w as usize, pitch: w as usize * 3, height: h as usize, format: turbojpeg::PixelFormat::RGB };
        let mut c = turbojpeg::Compressor::new().unwrap();
        c.set_quality(95).unwrap();
        let bytes = c.compress_to_vec(pixels).unwrap();
        let shown = decode(&bytes, "a.jpg").unwrap();
        let before = to_color_image(jpeg_scaled(&bytes, u32::MAX).unwrap().resize(MAX_SIDE, MAX_SIDE, image::imageops::FilterType::Triangle));
        assert_eq!(shown.resolution(), before.resolution());
        assert_eq!(own_size(&shown), Some([w, h]));
        let diff: Vec<u8> = shown.pixels().iter().zip(before.pixels()).flat_map(|(a, b)| [a.r().abs_diff(b.r()), a.g().abs_diff(b.g()), a.b().abs_diff(b.b())]).collect();
        let mean = diff.iter().map(|&d| f64::from(d)).sum::<f64>() / diff.len() as f64;
        assert!(mean < 2.0, "mean difference {mean}");
        // EXIF orientation 6 (turned 90°), in an APP1 segment after SOI.
        let mut app1 = vec![0xFF, 0xE1, 0, 34];
        app1.extend(b"Exif\0\0II*\0");
        app1.extend(8u32.to_le_bytes());
        app1.extend(1u16.to_le_bytes());
        app1.extend([0x12, 0x01, 3, 0, 1, 0, 0, 0, 6, 0, 0, 0]);
        app1.extend(0u32.to_le_bytes());
        let turned = [&bytes[..2], &app1, &bytes[2..]].concat();
        let shown = decode(&turned, "a.jpg").unwrap();
        assert_eq!(shown.resolution(), [before.resolution()[1], before.resolution()[0]]);
        assert_eq!(own_size(&shown), Some([h, w]));
        let o = crate::encode::Options { format: crate::encode::Format::Jpeg, jpeg_lossless: true, ..Default::default() };
        let lossless = crate::encode::Original::with_meta(DynamicImage::ImageRgb8(image::RgbImage::new(8200, 4)), &[]).encode(&o).unwrap();
        let shown = decode(&lossless, "a.jpg").unwrap();
        assert_eq!((shown.resolution(), own_size(&shown)), ([8192, 4], Some([8200, 4])));
    }

    /// The thumbnail of a JPEG smaller than the thumbnail is the picture at its own size, as a
    /// PNG's: libjpeg-turbo can also read a JPEG enlarged (9/8 up to 2/1), and a 200 × 150 one
    /// came out read at 275 × 207 and brought back to 256 × 192, softer (audit 3.16, #220). A
    /// larger JPEG is still read reduced, and read whole it keeps its own size.
    #[test]
    fn small_jpeg_thumbnail_not_enlarged() {
        let jpeg = |w: u32, h: u32| {
            let img = image::RgbImage::from_fn(w, h, |x, y| image::Rgb([(x * 7 % 256) as u8, (y * 5 % 256) as u8, if (x / 9 + y / 9) % 2 == 0 { 220 } else { 30 }]));
            let pixels = turbojpeg::Image { pixels: img.as_raw().as_slice(), width: w as usize, pitch: w as usize * 3, height: h as usize, format: turbojpeg::PixelFormat::RGB };
            turbojpeg::Compressor::new().unwrap().compress_to_vec(pixels).unwrap()
        };
        let mut png = Vec::new();
        DynamicImage::ImageRgb8(image::RgbImage::new(200, 150)).write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let size = |img: DynamicImage| (img.width(), img.height());
        assert_eq!(size(thumbnail(&png, "small.png", 256).unwrap()), (200, 150));
        assert_eq!(size(thumbnail(&jpeg(200, 150), "small.jpg", 256).unwrap()), (200, 150));
        assert_eq!(size(thumbnail(&jpeg(1024, 768), "large.jpg", 256).unwrap()), (256, 192));
        assert_eq!(size(decode_full(&jpeg(200, 150), "small.jpg").unwrap()), (200, 150));
    }

    /// Of an animation and of a TIFF with more pages only the first frame or page is decoded.
    #[test]
    fn first_frame_only() {
        use eframe::egui::Color32;
        let (red, blue) = (image::Rgba([255, 0, 0, 255]), image::Rgba([0, 0, 255, 255]));
        let mut gif = Vec::new();
        let frame = |c| image::Frame::new(image::RgbaImage::from_pixel(4, 4, c));
        image::codecs::gif::GifEncoder::new(&mut gif).encode_frames([frame(red), frame(blue)]).unwrap();
        let first = decode(&gif, "a.gif").unwrap().pixels()[0];
        assert!(first.r() > 200 && first.b() < 50, "{first:?}");
        let mut tiff = Vec::new();
        let mut enc = tiff::encoder::TiffEncoder::new(std::io::Cursor::new(&mut tiff)).unwrap();
        for c in [[255u8, 0, 0], [0, 0, 255]] {
            enc.write_image::<tiff::encoder::colortype::RGB8>(4, 4, &c.repeat(16)).unwrap();
        }
        assert_eq!(decode(&tiff, "a.tif").unwrap().pixels()[0], Color32::RED);
    }

    #[test]
    fn decoders() {
        assert!(is_image("a.JXL") && is_image("c.CR3"));
        assert!(kind("a.SRF") == Some(Kind::Raw) && kind("b.sr2") == Some(Kind::Raw) && kind("c.x3f") == Some(Kind::Raw));
        assert_eq!(is_image("b.heic"), cfg!(feature = "heif"));
        assert!(is_image("d.psd") && is_image("g.pcx") && is_image("h.jp2") && is_image("i.cur"));
        assert!(is_image("j.jfif") && is_image("k.JPE"));
        assert_eq!(is_image("d.xcf"), cfg!(feature = "magick"));
        assert!(!is_image("e.txt") && !is_image("f.pdf") && !is_image("no_extension"));
        assert!(is_video("a.MP4") && is_media("b.mov") && !is_image("c.mkv") && !is_video("d.ts") && !is_video("e.jpg"));
        assert!(is_audio("a.M4A") && is_media("b.opus") && is_played("c.flac") && !is_video("d.mp3") && !is_audio("e.mka.txt"));

        let svg_src = br#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="10"><rect width="20" height="10" fill="red"/></svg>"#;
        let img = decode(svg_src, "x.svg").unwrap();
        assert_eq!(img.resolution(), [2048, 1024]);
        // The status bar says the SVG's own size, as the metadata panel.
        assert_eq!(own_size(&img), Some([20, 10]));
        assert_eq!(img.pixels()[0], eframe::egui::Color32::RED);
        // Its own size in the metadata panel, not the one it is drawn at; no colour model.
        let h = header(svg_src, "x.svg").unwrap();
        assert_eq!((h.format.as_str(), h.size, h.color.is_none()), ("SVG", [20, 10], true));
        assert!(header(b"I am not an image", "x.svg").is_none() && header(b"I am not an image", "x.dng").is_none());

        let mut png = Vec::new();
        RgbaImage::new(3, 2).write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        // Wrong extension: the PNG content is recognised anyway.
        assert_eq!(decode(&png, "photo.heic").unwrap().resolution(), [3, 2]);

        // TGA has no signature: the extension must be enough.
        let mut tga = Vec::new();
        RgbaImage::new(4, 1).write_to(&mut Cursor::new(&mut tga), image::ImageFormat::Tga).unwrap();
        assert_eq!(decode(&tga, "x.tga").unwrap().resolution(), [4, 1]);

        assert!(decode(b"I am not an image", "x.jpg").is_err());
        assert_eq!(thumbnail(&png, "x.png", 2).unwrap().width(), 2);
    }

    /// The three ways an SVG becomes pixels (a picture, the app's icon, an interface icon) give
    /// the colours unmultiplied: a half-transparent orange square stays orange, half covering.
    #[test]
    fn svg_pixels_come_unmultiplied() {
        let half = r##"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><rect width="8" height="8" fill="#ff8000" fill-opacity="0.5"/></svg>"##;
        let near = |got: [u8; 4], what: &str| assert!(got.iter().zip([255u8, 128, 0, 128]).all(|(&g, w)| g.abs_diff(w) <= 2), "{what}: {got:?}");
        let img = svg(half.as_bytes()).unwrap().0.to_rgba8();
        near(img.get_pixel(img.width() / 2, img.height() / 2).0, "picture");
        near(crate::icons::render(half, 8).pixels()[4 * 8 + 4].to_srgba_unmultiplied(), "interface icon");
        // The app's icon: its pixels as tiny-skia draws them, each one unmultiplied.
        let side = 48;
        let tree = usvg::Tree::from_data(crate::test_copy::ICON_SVG, &usvg_plain()).unwrap();
        let scale = side as f32 / tree.size().width().max(tree.size().height());
        let mut pixmap = tiny_skia::Pixmap::new(side, side).unwrap();
        resvg::render(&tree, tiny_skia::Transform::from_scale(scale, scale), &mut pixmap.as_mut());
        let want: Vec<u8> = pixmap.pixels().iter().flat_map(|p| {
            let c = p.demultiply();
            [c.red(), c.green(), c.blue(), c.alpha()]
        }).collect();
        let icon = app_icon(side).unwrap();
        assert_eq!((icon.dimensions(), icon.into_raw()), ((side, side), want));
    }

    /// An SVG under another picture's name is recognised by its content and drawn by resvg, as
    /// under its own name (at `SVG_SIDE`): ImageMagick may not read SVGs (`magick_reads`).
    #[test]
    fn an_svg_named_jpg_is_drawn_by_resvg() {
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="10"><rect width="20" height="10" fill="red"/></svg>"#;
        let starts = [
            String::new(),
            "\u{FEFF}".into(),
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"no\"?>\n<!-- Created with an editor -->\n".into(),
            "<?xml version=\"1.0\"?>\n<!DOCTYPE svg PUBLIC \"-//W3C//DTD SVG 1.1//EN\" \"http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd\" [\n<!ENTITY ns \"x\">\n]>\n".into(),
        ];
        for start in starts {
            let bytes = format!("{start}{svg}").into_bytes();
            let img = decode(&bytes, "x.jpg").map(|i| (i.resolution(), i.pixels()[0]));
            assert_eq!(img, Ok(([2048, 1024], eframe::egui::Color32::RED)), "starting with {start:?}");
            assert!(sniff(&bytes) == Some(Kind::Svg), "not recognised: {start:?}");
            assert_eq!(decode_full(&bytes, "x.jpg").map(|i| (i.width(), i.height())), Ok((2048, 1024)));
            assert_eq!(thumbnail(&bytes, "x.png", 64).map(|i| (i.width(), i.height())), Ok((64, 32)));
        }
        // Other XML, a page with an SVG inside, a text: not taken for SVGs, and not opened.
        let others: [&[u8]; 6] = [
            br#"<?xml version="1.0"?><note><to>x</to></note>"#,
            br#"<!DOCTYPE html><html><body><svg xmlns="http://www.w3.org/2000/svg" width="2" height="2"/></body></html>"#,
            br#"<svgfoo xmlns="http://www.w3.org/2000/svg" width="2" height="2"/>"#,
            b"< not a tag",
            b"a text about <svg> files",
            b"<",
        ];
        for bytes in others {
            assert!(sniff(bytes).is_none(), "taken for an SVG: {:?}", String::from_utf8_lossy(bytes));
            assert!(decode(bytes, "x.jpg").is_err());
        }
    }

    /// Regenerates `assets/eyecansee.ico` (icon of the Windows executable, see `build.rs`) from the
    /// SVG, to be run again if the SVG changes: `cargo test --no-default-features make_ico -- --ignored`.
    /// With `--features test-copy` it makes the red `assets/eyecansee-prova.ico` and `.png`.
    #[test]
    #[ignore = "rewrites assets/eyecansee.ico: by name, when the SVG changes"]
    fn make_ico() {
        use image::codecs::ico::{IcoEncoder, IcoFrame};
        let frames: Vec<_> = [16, 24, 32, 48, 64, 128, 256]
            .into_iter()
            .map(|side| {
                let img = app_icon(side).unwrap();
                IcoFrame::as_png(img.as_raw(), side, side, image::ExtendedColorType::Rgba8).unwrap()
            })
            .collect();
        let base = format!("{}/assets/{}", env!("CARGO_MANIFEST_DIR"), crate::test_copy::NAME);
        IcoEncoder::new(std::fs::File::create(format!("{base}.ico")).unwrap()).encode_images(&frames).unwrap();
        // The test copy's .desktop on Linux points to a PNG (tools/test-copy/install-linux.sh).
        if cfg!(feature = "test-copy") {
            app_icon(256).unwrap().save(format!("{base}.png")).unwrap();
        }
    }

    /// Where thumbnail time goes, on one thread:
    /// `EYECANSEE_SAMPLES=/folder cargo test --release thumb_timing -- --ignored --nocapture`
    #[test]
    #[ignore = "a measure: EYECANSEE_SAMPLES, in --release"]
    fn thumb_timing() {
        use std::time::{Duration, Instant};
        let dir = std::env::var("EYECANSEE_SAMPLES").expect("EYECANSEE_SAMPLES not set");
        let (mut n, mut dec, mut resize, mut fast) = (0, Duration::ZERO, Duration::ZERO, Duration::ZERO);
        for p in std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()) {
            let name = p.file_name().unwrap().to_string_lossy().into_owned();
            let Ok(bytes) = std::fs::read(&p) else { continue };
            let t = Instant::now();
            let Ok(img) = decode_any(&bytes, &name) else { continue };
            dec += t.elapsed();
            let t = Instant::now();
            let small = img.thumbnail(256, 256);
            resize += t.elapsed();
            let t = Instant::now();
            let thumb = thumbnail(&bytes, &name, 256).unwrap();
            fast += t.elapsed();
            assert_eq!((thumb.width(), thumb.height()), (small.width(), small.height()), "{name}");
            n += 1;
        }
        let n = n.max(1);
        println!("{n} files, per file: full decoding {:?} + resize {:?}; thumbnail() {:?}", dec / n, resize / n, fast / n);
    }

    /// The size the metadata panel gives a RAW file, from its structure, against the developed
    /// picture (or turned by its orientation), and how long each takes:
    /// `EYECANSEE_SAMPLES=/folder cargo test --release raw_header -- --ignored --nocapture`
    #[test]
    #[ignore = "a measure: EYECANSEE_SAMPLES, in --release"]
    fn raw_header() {
        let dir = std::env::var("EYECANSEE_SAMPLES").expect("EYECANSEE_SAMPLES not set");
        let mut paths: Vec<_> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect();
        paths.sort();
        for p in paths {
            let name = p.file_name().unwrap().to_string_lossy().into_owned();
            if kind(&name) != Some(Kind::Raw) {
                continue;
            }
            let bytes = std::fs::read(&p).unwrap();
            let t = std::time::Instant::now();
            let h = header(&bytes, &name);
            let fast = t.elapsed();
            let t = std::time::Instant::now();
            let img = raw(&bytes);
            let slow = t.elapsed();
            let (Some(h), Ok(img)) = (h, img) else {
                println!("{name:60} not read; header {fast:?}, development {slow:?}");
                continue;
            };
            let c = h.color.unwrap();
            println!("{name:60} {} {:?} rgb {}; header {fast:?}, developed {:?} {:?} in {slow:?}", h.format, h.size, c.rgb, [img.width(), img.height()], img.color());
            let d = Color::from(img.color());
            assert_eq!((c.rgb, c.alpha, c.bits), (d.rgb, d.alpha, d.bits), "{name}");
            let [w, h] = h.size;
            assert!((w, h) == (img.width(), img.height()) || (h, w) == (img.width(), img.height()), "{name}");
        }
    }

    // `notes/test-files` is the developer's private collection: the tests that read it are left out on
    // purpose (`#[ignore]`). The public zips of the `test-files` release hold other files.
    /// The RAW files of #7 (`test-files/online/raw` of the notes): Sony SRF and SR2 developed by
    /// rawler, the Phase One P40+ (unknown to rawler) by ImageMagick with LibRaw at full size, not
    /// its 304×220 thumbnail; the Sigma X3F read by no one, without a panic in the metadata.
    /// `EYECANSEE_RAW=/folder cargo test --release raw_issue7_live -- --ignored --nocapture`
    #[test]
    #[ignore = "RAW files of the private collection: EYECANSEE_RAW"]
    fn raw_issue7_live() {
        let dir = std::path::PathBuf::from(std::env::var("EYECANSEE_RAW").expect("EYECANSEE_RAW not set"));
        let read = |name: &str| std::fs::read(dir.join(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
        let mut sizes = vec![("Sony-DSCF828.srf", [3264, 2448]), ("Sony-DSCR1-adobergb.sr2", [3888, 2592])];
        if cfg!(feature = "magick") {
            sizes.push(("PhaseOne-P40plus-iiqS.iiq", [3658, 2740]));
        }
        for (name, [w, h]) in sizes {
            let bytes = read(name);
            let img = decode_full(&bytes, name).unwrap_or_else(|e| panic!("{name}: {e}"));
            println!("{name}: {}x{}", img.width(), img.height());
            assert_eq!((img.width(), img.height()), (w, h), "{name}");
            assert!(thumbnail(&bytes, name, 256).is_ok() && crate::meta::read_file(&bytes, name).is_some(), "{name}");
        }
        for name in ["Sigma-DP1.x3f", "Sigma-dp2Quattro.x3f"] {
            let bytes = read(name);
            assert!(decode_full(&bytes, name).is_err(), "{name}");
            // Without a panic, whatever it finds.
            println!("{name}: metadata {}", crate::meta::read_file(&bytes, name).is_some());
        }
    }

    /// Manual check on real files:
    /// `EYECANSEE_SAMPLES=/folder cargo test samples -- --ignored --nocapture`
    /// With `EYECANSEE_SAMPLES_OUT=/folder` every decoded image is also saved there as PNG, to look at.
    #[test]
    #[ignore = "files of your own: EYECANSEE_SAMPLES"]
    fn samples() {
        let dir = std::env::var("EYECANSEE_SAMPLES").expect("EYECANSEE_SAMPLES not set");
        let out = std::env::var_os("EYECANSEE_SAMPLES_OUT").map(std::path::PathBuf::from);
        let mut paths: Vec<_> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).filter(|p| p.is_file()).collect();
        paths.sort();
        for p in paths {
            let name = p.file_name().unwrap().to_string_lossy().into_owned();
            let t = std::time::Instant::now();
            match decode(&std::fs::read(&p).unwrap(), &name) {
                Ok(img) => {
                    println!("OK   {name:28} {:?} {:?}", img.resolution(), t.elapsed());
                    if let Some(out) = &out {
                        let [w, h] = img.resolution().map(|s| s as u32);
                        let rgba = RgbaImage::from_raw(w, h, img.as_raw().to_vec()).unwrap();
                        rgba.save(out.join(format!("{name}.png"))).unwrap();
                    }
                }
                Err(e) => println!("ERR  {name:28} {e}"),
            }
        }
    }

    /// Audit 3.4 (#177): a PNG of a few bytes whose header declares `w` × `h` pixels.
    pub(crate) fn audit_png(w: u32, h: u32) -> Vec<u8> {
        use std::io::Write;
        let chunk = |kind: &[u8; 4], data: &[u8]| {
            let mut c = flate2::Crc::new();
            c.update(kind);
            c.update(data);
            [&(data.len() as u32).to_be_bytes()[..], kind, data, &c.sum().to_be_bytes()].concat()
        };
        let mut ihdr = [w.to_be_bytes(), h.to_be_bytes()].concat();
        ihdr.extend([8, 2, 0, 0, 0]);
        let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
        z.write_all(&[0; 64]).unwrap();
        [&b"\x89PNG\r\n\x1a\n"[..], &chunk(b"IHDR", &ihdr), &chunk(b"IDAT", &z.finish().unwrap()), &chunk(b"IEND", &[])].concat()
    }

    /// The error of a picture too large, not one from a decoder that tried and failed.
    fn too_large<T>(r: std::result::Result<T, String>) -> bool {
        r.is_err_and(|e| crate::pixel_limit::is_too_large(&e))
    }

    /// Audit 3.4: a file of 68 bytes that declares 60000 x 60000 pixels is refused before the
    /// picture's memory (10.8 GB) is asked for, for the thumbnail and for the whole picture.
    #[test]
    fn audit_3_4_png_thumbnail() {
        assert!(too_large(thumbnail(&audit_png(60000, 60000), "x.png", 256)));
    }

    #[test]
    fn audit_3_4_png_full() {
        assert!(too_large(decode_full(&audit_png(60000, 60000), "x.png")));
    }

    /// The same for a JPEG whose header says 65535 x 65535: the viewer decodes it at full size
    /// (more than 60 s of work before).
    #[test]
    fn audit_3_4_jpeg_viewer() {
        let mut jpeg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new(&mut jpeg).encode(&[90; 16 * 16 * 3], 16, 16, image::ExtendedColorType::Rgb8).unwrap();
        // SOF0: marker, length, precision, height, width.
        let sof = jpeg.windows(2).position(|w| w == [0xFF, 0xC0]).unwrap();
        jpeg[sof + 5..sof + 9].copy_from_slice(&[0xFF; 4]);
        assert!(too_large(decode(&jpeg, "x.jpg")));
        assert!(too_large(thumbnail(&jpeg, "x.jpg", 256)));
    }

    /// ImageMagick, the last decoder tried, refuses too, from the size it pings (`magick_size`).
    #[cfg(feature = "magick")]
    #[test]
    fn audit_3_4_magick() {
        let e = magick(&audit_png(60000, 60000), None).unwrap_err().to_string();
        assert!(crate::pixel_limit::is_too_large(&e), "{e}");
    }

    /// Audit 3.4: a PSD whose header says 30000 x 30000 (the most the format allows, 900
    /// megapixels: 3.6 GB before), with little else.
    #[test]
    fn audit_3_4_psd_header() {
        let mut psd = b"8BPS\x00\x01\x00\x00\x00\x00\x00\x00\x00\x03".to_vec();
        psd.extend([30000u32.to_be_bytes(), 30000u32.to_be_bytes()].concat());
        psd.extend([0, 8, 0, 3]);
        // No colour data, no resources, no layers; then the picture, not compressed, cut short.
        psd.extend([0u8; 12]);
        psd.extend([0, 0]);
        psd.extend([0u8; 64]);
        assert!(too_large(decode_full(&psd, "x.psd")));
    }

    /// A Mamiya ZD RAW file (MEF, a TIFF that rawler reads) of 179 bytes whose sensor declares
    /// `w` × `h` pixels: make, model, the colour filter and 64 bytes of sensor data.
    pub(crate) fn audit_mef(w: u32, h: u32) -> Vec<u8> {
        let (make, model) = (&b"Mamiya-OP Co.,Ltd.\0"[..], &b"MAMIYA ZD\0"[..]);
        // Header, then one directory of 6 entries (2 + 6 × 12 + 4 bytes), then the strings and the data.
        let at_make = 8 + 2 + 6 * 12 + 4;
        let (at_model, at_data) = (at_make + make.len() as u32, at_make + (make.len() + model.len()) as u32);
        let entry = |tag: u16, kind: u16, count: u32, value: u32| [&tag.to_le_bytes()[..], &kind.to_le_bytes(), &count.to_le_bytes(), &value.to_le_bytes()].concat();
        let mut mef = b"II*\0\x08\0\0\0\x06\0".to_vec();
        mef.extend(entry(0x100, 4, 1, w));
        mef.extend(entry(0x101, 4, 1, h));
        mef.extend(entry(0x10F, 2, make.len() as u32, at_make));
        mef.extend(entry(0x110, 2, model.len() as u32, at_model));
        mef.extend(entry(0x111, 4, 1, at_data));
        // CFAPattern, RGGB.
        mef.extend(entry(0x828E, 1, 4, u32::from_le_bytes([0, 1, 1, 2])));
        mef.extend([0; 4]);
        mef.extend([make, model, &[0; 64]].concat());
        mef
    }

    /// Audit DS4 (27/11): a RAW file that is not a DNG, of a few bytes, whose sensor declares
    /// 40000 x 14000 pixels (560 megapixels, over the ceiling): refused before rawler asks for the
    /// memory of its sensor (1.1 GB at 16 bits), for the picture and for the metadata panel. Few
    /// rows of many pixels, so that rawler, asked, would set aside that memory without filling it.
    #[test]
    fn audit_ds4_raw_not_dng() {
        let mef = audit_mef(40000, 14000);
        let caught = |f: &dyn Fn() -> bool| std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or(false);
        let (refused, most) = crate::test_alloc::peak(|| caught(&|| too_large(decode_full(&mef, "x.mef"))));
        assert!(most < 64 << 20, "{most} bytes held to open it");
        assert!(refused, "not refused as too large");
        let (_, most) = crate::test_alloc::peak(|| caught(&|| header(&mef, "x.mef").is_none()));
        assert!(most < 64 << 20, "{most} bytes held for its metadata");
    }

    /// ImageMagick, as `magick_init` leaves it, reads only pictures of the formats EyeCanSee
    /// opens (by the extension it knows them by), not drawings, documents, scripts or addresses
    /// (which can read other files or start other programs), and starts no other program: asked
    /// to the library linked, its policy and the formats it knows.
    #[cfg(feature = "magick")]
    #[test]
    fn magick_reads_only_pictures_eyecansee_opens() {
        use magick_rust::bindings::{IsRightsAuthorized, MagickBooleanType, PolicyDomain, PolicyRights};
        use std::ffi::{CStr, CString};
        magick_init().unwrap();
        let may = |domain, rights, what: &str| {
            let c = CString::new(what).unwrap();
            // SAFETY: ImageMagick started above; the name lives through the call.
            unsafe { IsRightsAuthorized(domain, rights, c.as_ptr()) == MagickBooleanType::MagickTrue }
        };
        let mut n = 0;
        // SAFETY: as above; the list is left to the end of the test.
        let all = unsafe { magick_rust::bindings::MagickQueryFormats(c"*".as_ptr(), &mut n) };
        // SAFETY: the list holds `n` NUL-terminated names.
        let formats: Vec<String> = (0..n).map(|i| unsafe { CStr::from_ptr(*all.add(i)) }.to_string_lossy().into_owned()).collect();
        assert!(formats.len() > 50, "{formats:?}");
        let picture = |f: &str| kind(&format!("x.{}", f.to_lowercase())).is_some_and(|k| k != Kind::Svg);
        let others: Vec<&String> = formats.iter().filter(|f| may(PolicyDomain::Coder, PolicyRights::Read, f) && !picture(f)).collect();
        assert!(others.is_empty(), "read by ImageMagick, not pictures EyeCanSee opens: {others:?}");
        for f in ["CR3", "CRM", "MVG", "MSL", "SVG", "PS", "EPS", "PDF", "TEXT", "TXT", "LABEL", "CAPTION", "EPHEMERAL", "URL", "HTTP", "HTTPS", "INLINE"] {
            assert!(!may(PolicyDomain::Coder, PolicyRights::Read, f), "{f} read");
        }
        for f in ["XCF", "PICT", "MIFF", "MNG", "JNG", "WPG", "PSB", "PSD", "PNG", "JPEG", "TIFF", "WEBP", "DNG", "CR2"] {
            assert!(may(PolicyDomain::Coder, PolicyRights::Read, f), "{f} not read");
        }
        // From ImageMagick 7.1.2-38 a coder is used only if the name of its module is allowed too.
        let module = |f: &str| {
            let c = CString::new(f).unwrap();
            // SAFETY: as above; the information and its name belong to ImageMagick, copied out here.
            unsafe {
                let e = magick_rust::bindings::AcquireExceptionInfo();
                let info = magick_rust::bindings::GetMagickInfo(c.as_ptr(), e);
                magick_rust::bindings::DestroyExceptionInfo(e);
                (!info.is_null()).then(|| CStr::from_ptr(magick_rust::bindings::GetMagickModuleName(info)).to_string_lossy().into_owned())
            }
        };
        for f in ["PSD", "MIFF", "EXIF", "XMP", "8BIM", "IPTC", "ICC", "ICM"] {
            assert!(may(PolicyDomain::Coder, PolicyRights::Write, f), "{f} not written");
            let m = module(f).unwrap_or_else(|| panic!("{f} unknown"));
            assert!(may(PolicyDomain::Coder, PolicyRights::Write, &m), "{f} not written: its module {m} not allowed");
        }
        // ICO (module ICON) and FF (FARBFELD) are read by `image`; their modules would be formats
        // EyeCanSee does not open.
        let refused: Vec<String> = magick_reads().into_iter().filter(|f| !["ICO", "FF"].contains(&f.as_str())).filter_map(|f| module(&f).filter(|m| !may(PolicyDomain::Coder, PolicyRights::Read, m)).map(|m| format!("{f} ({m})"))).collect();
        assert!(refused.is_empty(), "read with their modules not allowed: {refused:?}");
        assert!(!may(PolicyDomain::Delegate, PolicyRights::Execute, "gs"), "other programs started");
        assert!(!may(PolicyDomain::Path, PolicyRights::Read, "@/etc/hosts"), "paths read from a list");
        // A drawing of ImageMagick, given as a picture, is not read by its content.
        let mvg = b"push graphic-context\nviewbox 0 0 4 4\nfill red\nrectangle 0,0 3,3\npop graphic-context\n";
        assert!(magick(mvg, None).is_err(), "a drawing read");
    }

    /// Audit 27/11, R11: of a file with many pictures ImageMagick reads only the first, the one
    /// shown. A small file can hold thousands of frames, each as large as `pixel_limit` allows;
    /// here 40 frames of 500 x 500 (80 MB in ImageMagick at 16 bits) in a GIF of a few KB.
    #[cfg(feature = "magick")]
    #[test]
    fn audit_r11_magick_reads_the_first_picture_only() {
        magick_init().unwrap();
        let frame = |v| image::Frame::new(image::RgbaImage::from_pixel(500, 500, image::Rgba([v, 0, 0, 255])));
        let mut gif = Vec::new();
        image::codecs::gif::GifEncoder::new(&mut gif).encode_frames((0..40u8).map(frame)).unwrap();
        assert!(gif.len() < 200_000, "{} bytes", gif.len());
        let wand = magick_read(&gif, None).unwrap();
        assert_eq!(wand.get_number_images(), 1, "pictures read of a GIF of {} bytes", gif.len());
        assert_eq!(wand.get_image_width(), 500);
    }

    /// R11N: of a file ImageMagick reads, `magick_meta` (when it is saved or converted) pings only
    /// the first picture, the one shown: the GIF of 40 frames of
    /// `audit_r11_magick_reads_the_first_picture_only` was pinged whole, 40 pictures held.
    #[cfg(feature = "magick")]
    #[test]
    fn r11n_magick_meta_pings_the_first_picture_only() {
        magick_init().unwrap();
        let frame = |v| image::Frame::new(image::RgbaImage::from_pixel(500, 500, image::Rgba([v, 0, 0, 255])));
        let mut gif = Vec::new();
        image::codecs::gif::GifEncoder::new(&mut gif).encode_frames((0..40u8).map(frame)).unwrap();
        let wand = meta_ping(&gif).expect("the GIF pinged");
        assert_eq!(wand.get_number_images(), 1, "pictures pinged of a GIF of 40 frames");
    }

    /// R11N: of a file of two pictures, each with its own EXIF (made-up makers), `magick_meta`
    /// gives the first one's, of the picture shown and saved.
    #[cfg(feature = "magick")]
    #[test]
    fn r11n_magick_meta_of_the_first_picture() {
        use image::ImageEncoder;
        magick_init().unwrap();
        let jpeg = |maker: &str| {
            let field = exif::Field { tag: exif::Tag::Make, ifd_num: exif::In::PRIMARY, value: exif::Value::Ascii(vec![maker.as_bytes().to_vec()]) };
            let mut jpeg = Vec::new();
            let mut e = image::codecs::jpeg::JpegEncoder::new(&mut jpeg);
            e.set_exif_metadata(crate::meta::write_exif(&[field], true).unwrap()).unwrap();
            e.write_image(&[200; 8 * 6 * 3], 8, 6, image::ExtendedColorType::Rgb8).unwrap();
            jpeg
        };
        let both = magick_rust::MagickWand::new();
        both.read_image_blob(jpeg("First maker")).unwrap();
        both.read_image_blob(jpeg("Last maker")).unwrap();
        let miff = both.write_images_blob("miff").unwrap();
        let exif = magick_meta(&miff).exif.expect("an EXIF");
        let read = exif::Reader::new().read_raw(exif).unwrap();
        let make = read.get_field(exif::Tag::Make, exif::In::PRIMARY).unwrap().display_value().to_string();
        assert_eq!(make, "\"First maker\"");
    }

    /// An XCF (GIMP) of `n` layers of `side` x `side` on a canvas as large: every layer is the
    /// same one, with no pixel data written (ImageMagick fills it with the background), so the
    /// file stays a few KB whatever its layers declare. Padded to `side` bytes: ImageMagick
    /// refuses a side longer than the file. `wide`: version 11, with a precision and offsets of
    /// 8 bytes (ImageMagick reads offsets of 8 bytes from version 4).
    fn xcf(n: usize, side: u32, wide: bool) -> Vec<u8> {
        let be = |v: &[u32]| v.iter().flat_map(|x| x.to_be_bytes()).collect::<Vec<u8>>();
        let off = |v: &[u32]| v.iter().flat_map(|&x| if wide { u64::from(x).to_be_bytes().to_vec() } else { x.to_be_bytes().to_vec() }).collect::<Vec<u8>>();
        let (magic, o) = if wide { (&b"gimp xcf v011\0"[..], 8) } else { (&b"gimp xcf file\0"[..], 4) };
        // Canvas, RGB, 8 bits (version 11), no property; the layers, ended by 0; no channel.
        let precision = if wide { be(&[150]) } else { Vec::new() };
        let head = [magic, &be(&[side, side, 0]), &precision, &be(&[0, 0])].concat();
        let layer = (head.len() + o * (n + 2)) as u32;
        // The layer (RGBA, named "L", no property), its hierarchy (4 bytes a pixel), one level
        // with no tile.
        let hierarchy = layer + 26 + 2 * o as u32;
        let level = hierarchy + 12 + 2 * o as u32;
        let body = [be(&[side, side, 1, 2]), b"L\0".to_vec(), be(&[0, 0]), off(&[hierarchy, 0]), be(&[side, side, 4]), off(&[level, 0]), be(&[side, side]), off(&[0])];
        let mut x = [head, off(&vec![layer; n]), off(&[0, 0]), body.concat()].concat();
        x.resize(x.len().max(side as usize + 1), 0);
        x
    }

    /// Audit 27/11, R11 (Q11): the layers of an XCF are all read, to be flattened, so their pixels
    /// together are held to the ceiling of a picture (`pixel_limit`), and a file beyond it is
    /// refused before ImageMagick reads them. Here 33 layers of 16 megapixels (553 in all, 8.8
    /// GB in ImageMagick at 16 bytes a pixel) in a file of 4 KB; 32 (the ceiling) still pass.
    #[cfg(feature = "magick")]
    #[test]
    fn audit_r11_xcf_layers_beyond_the_ceiling() {
        magick_init().unwrap();
        let side = 4096;
        let all = 32 * u64::from(side * side);
        assert_eq!(all, crate::pixel_limit::MAX_PIXELS);
        for wide in [false, true] {
            let (over, at) = (xcf(33, side, wide), xcf(32, side, wide));
            assert!(over.len() < 8192, "{} bytes", over.len());
            assert!(too_large(magick_size(&over, Some("xcf")).map_err(|e| e.to_string())), "33 layers of {side} x {side} not refused");
            assert!(too_large(magick_size(&over, None).map_err(|e| e.to_string())));
            assert!(too_large(decode_full(&over, "x.xcf")));
            assert!(magick_size(&at, Some("xcf")).unwrap(), "32 layers, all to be read ({wide})");
        }
    }

    /// The layers of an XCF are added up from its header with no memory asked for: 2048 layers of
    /// 10 x 10 (the most, Q16), 100000 (refused; ImageMagick's ping of 20000 held 920 MB) and the 33
    /// refused above. The error says the canvas.
    #[cfg(feature = "magick")]
    #[test]
    fn audit_r11_xcf_check_holds_no_memory() {
        for wide in [false, true] {
            let (most_layers, many, over) = (xcf(2048, 10, wide), xcf(100_000, 10, wide), xcf(33, 4096, wide));
            let (r, most) = crate::test_alloc::peak(|| xcf::check(&most_layers));
            assert!(r.is_ok() && most < 1024, "{r:?}, {most} bytes");
            let (r, most) = crate::test_alloc::peak(|| xcf::check(&many));
            assert!(r.is_err() && most < 1024, "{r:?}, {most} bytes");
            let (r, most) = crate::test_alloc::peak(|| xcf::check(&over));
            assert!(most < 1024, "{most} bytes");
            let e = r.unwrap_err();
            assert!(crate::pixel_limit::is_too_large(&e), "{e}");
            assert_eq!(e.split_once('\u{1}').unwrap().1, "4096 × 4096");
        }
    }

    /// Audit 27/11, R11 (Q14): ImageMagick holds about 48 KB for every layer of an XCF, whatever
    /// its size (5000 layers of 100 x 100, 50 megapixels in a file of about 20 KB, asked for about
    /// 1 GB), so in the sum of the layers each counts at least 512 x 512 pixels (Q16): 2048 layers
    /// at most. Those 5000 layers of 100 x 100 are refused from the header, before ImageMagick
    /// reads every layer (only the first is pinged here).
    #[cfg(feature = "magick")]
    #[test]
    fn audit_r11_q14_xcf_many_small_layers() {
        magick_init().unwrap();
        for wide in [false, true] {
            let many = xcf(5000, 100, wide);
            assert!(many.len() < 131_072, "{} bytes", many.len());
            assert!(too_large(xcf::check(&many)), "5000 layers of 100 x 100 not refused ({wide})");
            assert!(too_large(magick_size(&many, Some("xcf")).map_err(|e| e.to_string())));
            assert!(xcf::check(&xcf(2048, 1, wide)).is_ok(), "2048 layers of 1 x 1 ({wide})");
            assert!(too_large(xcf::check(&xcf(2049, 1, wide))), "2049 layers of 1 x 1 ({wide})");
        }
    }

    /// Audit 0.80.0, N06.1: ImageMagick reads the version of an XCF with `strtoul` (a space or a sign
    /// before the digits) and its signature in either case; the header was walked as version 0 there, or
    /// not at all, and its layers were not counted. Here 2049 layers of 1 x 1, one more than allowed:
    /// refused before ImageMagick's ping of all of them, when it takes the file as an XCF.
    #[cfg(feature = "magick")]
    #[test]
    fn n06_1_xcf_whose_version_is_written_otherwise() {
        magick_init().unwrap();
        for magic in [b"gimp xcf v 11\0", b"gimp xcf v+11\0", b"gimp xcf x011\0", b"gimp xcf v11 \0", b"gimp xcf v0110", b"GIMP XCF v011\0"] {
            let mut file = xcf(2049, 1, true);
            file[..14].copy_from_slice(magic);
            let name = String::from_utf8_lossy(magic).into_owned();
            assert!(xcf::check(&file).is_err(), "{name:?}: its layers not counted");
            assert!(magick_size(&file, Some("xcf")).is_err(), "{name:?}: every layer read");
        }
    }

    /// Every picture under `EYECANSEE_SAMPLES` (the private collection, `notes/test-files`), by
    /// its name and renamed `.jpg` (read by its content), with its thumbnail and, for the formats
    /// handed to ImageMagick, the metadata it gives: one line each, to compare between two builds.
    /// `EYECANSEE_SAMPLES=… cargo test formats_outcome_live -- --ignored --nocapture | grep '^outcome'`
    #[test]
    #[ignore = "files of your own: EYECANSEE_SAMPLES"]
    fn formats_outcome_live() {
        let root = std::env::var("EYECANSEE_SAMPLES").expect("EYECANSEE_SAMPLES not set");
        let (mut files, mut dirs) = (Vec::new(), vec![std::path::PathBuf::from(&root)]);
        while let Some(d) = dirs.pop() {
            for p in std::fs::read_dir(d).unwrap().map(|e| e.unwrap().path()) {
                if p.is_dir() {
                    dirs.push(p);
                } else if is_image(&p.to_string_lossy()) && !crate::model::is_model(&p.to_string_lossy()) && !crate::cad::is_cad(&p.to_string_lossy()) {
                    files.push(p);
                }
            }
        }
        files.sort();
        let said = |r: std::result::Result<DynamicImage, String>| match r {
            Ok(img) => format!("ok {}x{}", img.width(), img.height()),
            Err(e) => format!("error {}", e.chars().take(100).collect::<String>().replace(['\n', '\t'], " ")),
        };
        for p in files {
            let name = p.strip_prefix(&root).unwrap().to_string_lossy().into_owned();
            let bytes = std::fs::read(&p).unwrap();
            let own = said(decode_full(&bytes, &name));
            let renamed = said(decode_full(&bytes, "renamed.jpg"));
            let thumb = thumbnail(&bytes, &name, 256).map(|t| format!("{}x{}", t.width(), t.height())).unwrap_or_else(|e| format!("error {}", e.chars().take(60).collect::<String>()));
            let meta = if is_magick(&name) {
                let m = magick_meta(&bytes);
                format!("exif {} xmp {} irb {} icc {}", m.exif.is_some(), m.xmp.is_some(), m.irb.is_some(), m.icc.is_some())
            } else if crate::psd::is_psd(&name) {
                let written = decode_full(&bytes, &name).map_err(|e| e.to_string()).and_then(|img| crate::psd::encode(&img, &bytes, false));
                format!("written again {}", written.is_ok())
            } else {
                String::new()
            };
            println!("outcome\t{name}\t{own}\t{renamed}\t{thumb}\t{meta}");
        }
    }

    /// A test SVG for DS2, `case` = `<kind>-<levels>`, and how deep its elements nest: `levels`
    /// elements of the kind one inside the other, in the root. `g`: groups around a square; `o`:
    /// groups with an opacity (drawn each on a layer of its own); `svg`: SVGs in SVGs; `a`: links;
    /// `tspan`: spans of a text; `svgz`: those spans gzipped; `image`: those spans in an SVG
    /// embedded (a data address) in an SVG one level deep; `chain`: SVGs embedded `levels` times,
    /// each one as deep as allowed; `use`: a chain of `<use>` each naming the group before;
    /// `twice`, `both`, `spaced`: that chain with each name taken again by an empty group after, with an
    /// `xlink:href` to nothing beside each `href`, with spaces around the address (audit 0.80.0, N25.2:
    /// usvg reads each as the chain); `ring`: groups whose `<use>` name each other in a ring.
    fn ds2_svg(case: &str) -> (Vec<u8>, usize) {
        let (kind, levels) = case.split_once('-').unwrap();
        let levels: usize = levels.parse().unwrap();
        // Small: each group with an opacity is drawn on a layer as large as what it holds.
        let square = r#"<rect width="0.1" height="0.1"/>"#;
        let (open, tag, inside) = match kind {
            "g" => ("<g>", "g", square),
            "o" => (r#"<g opacity="0.9">"#, "g", square),
            "svg" => (r#"<svg width="10" height="10">"#, "svg", square),
            "a" => ("<a>", "a", square),
            _ => ("<tspan>", "tspan", "a"),
        };
        let body = open.repeat(levels) + inside + &format!("</{tag}>").repeat(levels);
        let body = if tag == "tspan" { format!(r#"<text x="1" y="8">{body}</text>"#) } else { body };
        // The root, then the text around the spans or the square inside the groups.
        let depth = levels + 2;
        let svg = |body: &str| format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10">{body}</svg>"#).into_bytes();
        match kind {
            "svgz" => {
                use std::io::Write;
                let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
                gz.write_all(&svg(&body)).unwrap();
                (gz.finish().unwrap(), depth)
            }
            "image" => (svg(&ds2_image(&svg(&body))), 2),
            // Groups each holding a `<use>` of the one before, flat in the file.
            "use" | "twice" | "both" | "spaced" => {
                let named = |k: usize| match kind {
                    "both" => format!(r##"<use href="#u{k}" xlink:href="#nothing"/>"##),
                    "spaced" => format!(r##"<use href=" #u{k} "/>"##),
                    _ => format!(r##"<use href="#u{k}"/>"##),
                };
                let chain: String = (1..=levels).map(|k| format!(r#"<g id="u{k}">{}</g>"#, named(k - 1))).collect();
                let again: String = (0..=levels).filter(|_| kind == "twice").map(|k| format!(r#"<g id="u{k}"/>"#)).collect();
                let body = format!(r#"<defs><g id="u0">{square}</g>{chain}</defs>{}{again}"#, named(levels));
                (svg(&format!(r#"<g xmlns:xlink="http://www.w3.org/1999/xlink">{body}</g>"#)), 2 * levels + 5)
            }
            // Clip paths, masks, patterns, markers and filters each naming the next, flat in the file (N25.d1).
            "clip" | "mask" | "pattern" | "marker" | "filter" => {
                let one = |k: usize, next: usize| match kind {
                    "clip" => format!(r##"<clipPath id="r{k}" clip-path="url(#r{next})">{square}</clipPath>"##),
                    "mask" => format!(r##"<mask id="r{k}" mask="url(#r{next})"><rect width="9" height="9" fill="white"/></mask>"##),
                    "pattern" => format!(r##"<pattern id="r{k}" width="1" height="1"><rect width="0.1" height="0.1" fill="url(#r{next}) red"/></pattern>"##),
                    "marker" => format!(r##"<marker id="r{k}"><path d="M0 0H1V1" stroke="red" marker-end="url(#r{next})"/></marker>"##),
                    _ => format!(r##"<filter id="r{k}"><feImage href="#i{k}"/></filter><g id="i{k}" filter="url(#r{next})">{square}</g>"##),
                };
                let tie = match kind { "clip" => "clip-path", "pattern" => "fill", "marker" => "marker-end", other => other };
                let chain: String = (0..levels).map(|k| one(k, k + 1)).collect();
                let depth = match kind { "clip" | "mask" => levels + 3, "filter" => 3 * levels + 3, _ => 2 * levels + 2 };
                (svg(&format!(r##"<defs>{chain}</defs><path d="M0 0H0.1V0.1z" {tie}="url(#r0)"/>"##)), depth)
            }
            // usvg follows a ring of three or more until its own limit of depth.
            "ring" => {
                let ring: String = (0..levels).map(|k| format!(r##"<g id="u{k}"><use href="#u{}"/></g>"##, (k + 1) % levels)).collect();
                (svg(&ring), usize::MAX)
            }
            // Each SVG within the limit, in groups up to it around the next one.
            "chain" => {
                let mut file = svg(square);
                for _ in 0..levels {
                    let around = SVG_MAX_DEPTH - 2;
                    file = svg(&("<g>".repeat(around) + &ds2_image(&file) + &"</g>".repeat(around)));
                }
                (file, SVG_MAX_DEPTH)
            }
            _ => (svg(&body), depth),
        }
    }

    /// An image of `svg`, by a data address.
    fn ds2_image(svg: &[u8]) -> String {
        use base64::Engine;
        format!(r#"<image width="10" height="10" href="data:image/svg+xml;base64,{}"/>"#, base64::engine::general_purpose::STANDARD.encode(svg))
    }

    /// Audit 0.80.0, N07.d1: a picture that says a side of 0 (a farbfeld and a PAM made up here) is a
    /// damaged file for the viewer, the grid and Convert, and closes nothing.
    #[test]
    fn n07_d1_pictures_with_a_side_of_zero_are_refused() {
        let farbfeld = |w: u32, h: u32| [&b"farbfeld"[..], &w.to_be_bytes(), &h.to_be_bytes()].concat();
        let pam = |w: u32, h: u32| format!("P7\nWIDTH {w}\nHEIGHT {h}\nDEPTH 3\nMAXVAL 255\nTUPLTYPE RGB\nENDHDR\n").into_bytes();
        for (w, h) in [(0, 500), (500, 0)] {
            for (name, file) in [("x.ff", farbfeld(w, h)), ("x.pam", pam(w, h))] {
                let read = [decode(&file, name).is_ok(), thumbnail(&file, name, 256).is_ok(), decode_full(&file, name).is_ok()];
                assert_eq!(read, [false; 3], "{name}, {w} × {h}");
            }
        }
    }

    /// Audit 27/11, DS2: SVGs with their elements nested deep, read by the functions of the viewer
    /// (`decode`), of the grid (`thumbnail`) and of the metadata (`header`) on a thread with the
    /// stack of the program's threads, 2 MiB: Rust's default and tokio's, and no thread of the
    /// program sets another. The cases run in a child process of this test binary, because an
    /// overflowed stack aborts the whole process (it did, before `SVG_MAX_DEPTH`, from 700 groups
    /// or 400 spans). A file nested `SVG_MAX_DEPTH` levels deep is read, a deeper one refused with
    /// an error, never an abort; an SVG embedded too deep, or deeper than the file around it
    /// leaves room for, is left out of it (12 embedded in each other, 126 levels each, aborted).
    #[test]
    fn ds2_deeply_nested_svg_is_an_error_not_a_crash() {
        const CHILD: &str = "EYECANSEE_TEST_DS2_CHILD";
        if std::env::var_os(CHILD).is_some() {
            // Each kind as deep as allowed (read), one level deeper (refused), and far deeper.
            let at = |kind: &str, more: usize| format!("{kind}-{}", SVG_MAX_DEPTH + more - ds2_svg(&format!("{kind}-0")).1);
            let edges = ["g", "o", "svg", "a", "tspan", "svgz"].into_iter().flat_map(|k| [at(k, 0), at(k, 1)]);
            let far = ["g-1000", "g-100000", "tspan-1000", "tspan-100000", "svgz-10000", "image-10000", "chain-12", "use-61", "use-62", "use-200", "ring-3"].map(String::from);
            // Read otherwise by us than by usvg, each counted three levels and overflowed the stack.
            let otherwise = ["twice", "both", "spaced"].into_iter().flat_map(|k| [61, 62, 200, 500].map(|n| format!("{k}-{n}")));
            let named = [("clip", 125), ("mask", 125), ("pattern", 63), ("marker", 63), ("filter", 41)].into_iter().flat_map(|(k, most)| [most, most + 1, 5000].map(|n| format!("{k}-{n}")));
            for case in edges.chain(far).chain(otherwise).chain(named) {
                let (bytes, depth) = ds2_svg(&case);
                let name = if case.starts_with("svgz") { "deep.svgz" } else { "deep.svg" };
                println!("ds2\t{case}");
                let read = std::thread::Builder::new()
                    .stack_size(2 * 1024 * 1024)
                    .spawn(move || (header(&bytes, name).is_some(), decode(&bytes, name).is_ok(), thumbnail(&bytes, name, 64).is_ok()))
                    .unwrap()
                    .join()
                    .unwrap();
                // An SVG embedded too deep is left out: the file around it is read.
                let read_all = depth <= SVG_MAX_DEPTH;
                assert_eq!(read, (read_all, read_all, read_all), "{case}: nested {depth} levels deep");
            }
            return;
        }
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "decode::tests::ds2_deeply_nested_svg_is_an_error_not_a_crash", "--nocapture", "--test-threads=1"])
            .env(CHILD, "1")
            .output()
            .unwrap();
        let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        // The last case named is the one that aborted, if one did.
        assert!(out.status.success() && text.contains("1 passed"), "{:?}\n{text}", out.status);
    }
}
