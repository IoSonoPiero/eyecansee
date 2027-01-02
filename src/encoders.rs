//! The encoders that need more than `image` gives: libjpeg-turbo for JPEG, libwebp for WebP, ravif
//! for AVIF, `tiff` for TIFF, with the metadata written into their containers. Split from
//! `encode.rs` on 2026-11-04.

use std::borrow::Cow;
use std::io::Cursor;

use image::{DynamicImage, RgbImage, RgbaImage};

use crate::encode::{Blocks, Chroma, Options, TiffCompression};
use crate::meta_write::{Dir, JPEG_PHOTOSHOP};
use tiff::tags::Type;

/// libjpeg-turbo; the metadata go in as APP segments, which it does not write.
/// The RGB pixels of `img`: its own if it has them, without a copy (audit 3.11).
fn rgb8(img: &DynamicImage) -> Cow<'_, RgbImage> {
    img.as_rgb8().map_or_else(|| Cow::Owned(img.to_rgb8()), Cow::Borrowed)
}

/// `rgb8` with transparency.
fn rgba8(img: &DynamicImage) -> Cow<'_, RgbaImage> {
    img.as_rgba8().map_or_else(|| Cow::Owned(img.to_rgba8()), Cow::Borrowed)
}

pub(crate) fn jpeg(img: &DynamicImage, o: &Options, b: &Blocks) -> Result<Vec<u8>, String> {
    let rgb = rgb8(img);
    let (w, h) = (rgb.width() as usize, rgb.height() as usize);
    let tj = |e: turbojpeg::Error| e.to_string();
    let mut c = turbojpeg::Compressor::new().map_err(tj)?;
    c.set_quality(o.jpeg_quality as i32).map_err(tj)?;
    let chroma = match o.chroma {
        // Lossless JPEG keeps every colour sample.
        _ if o.jpeg_lossless => turbojpeg::Subsamp::None,
        Chroma::Full => turbojpeg::Subsamp::None,
        Chroma::Half => turbojpeg::Subsamp::Sub2x1,
        Chroma::Quarter => turbojpeg::Subsamp::Sub2x2,
        Chroma::Grey => turbojpeg::Subsamp::Gray,
    };
    c.set_subsamp(chroma).map_err(tj)?;
    c.set_progressive(o.progressive).map_err(tj)?;
    c.set_optimize(o.optimize).map_err(tj)?;
    c.set_arithmetic(o.arithmetic).map_err(tj)?;
    c.set_lossless(o.jpeg_lossless).map_err(tj)?;
    let image = turbojpeg::Image { pixels: rgb.as_raw().as_slice(), width: w, pitch: w * 3, height: h, format: turbojpeg::PixelFormat::RGB };
    let mut file = c.compress_to_vec(image).map_err(tj)?;
    // The original's density in place of libjpeg-turbo's 1:1 without unit.
    if let Some(d) = b.density {
        crate::encode::jfif::set(&mut file, crate::encode::density::to_jfif(d));
    }
    Ok(jpeg_meta(file, b))
}

/// What a JPEG leaves out of the metadata it is given, too large for its segments even made
/// smaller (#217): said in the summary of Convert and in the question of the editor's save.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct LeftOut {
    pub exif: bool,
    pub xmp: bool,
    /// The Photoshop block, with the IPTC.
    pub iptc: bool,
    /// The colour profile.
    pub icc: bool,
    /// Not metadata, so not in `any` nor `parts`: a drawing saved with some of its pictures drawn
    /// as their frame only, too many to draw (`cad_image::Pictures`, audit 15/12 M.3).
    pub pictures: bool,
    /// Said on its own, neither in `any` nor in `parts`: metadata of the original that cannot be read
    /// (`encode::Original::unread`).
    pub unread: bool,
    /// Not metadata either: the end of the original is missing, and the new file has the part of the
    /// picture there is (`decode::cut`).
    pub cut: bool,
}

/// Stands for the language's "and" in `LeftOut::parts` where no language is at hand (a batch
/// in the background): the summary puts the word in (`batch_summary::item`).
pub const AND: &str = "\u{2}";

impl LeftOut {
    pub fn any(self) -> bool {
        self.exif || self.xmp || self.iptc || self.icc
    }

    /// The lines on what of the original could not be read (`cut`, `unread`), as Fluent ids: those of
    /// Save as… and of the question of the editor's save.
    pub fn not_whole(self) -> impl Iterator<Item = &'static str> {
        [(self.cut, "save-end-missing"), (self.unread, "save-meta-unread")].into_iter().filter(|(on, _)| *on).map(|(_, id)| id)
    }

    /// The names of what is left out, as the user knows them, the last two joined by `and`
    /// ("EXIF and XMP", "EXIF, XMP and IPTC"; Piero, 22/11): the names are the same in every
    /// language, `and` is the language's (`list-and`).
    pub fn parts(self, and: &str) -> String {
        let names: Vec<_> = [(self.exif, "EXIF"), (self.xmp, "XMP"), (self.iptc, "IPTC"), (self.icc, "ICC")].into_iter().filter(|(on, _)| *on).map(|(_, n)| n).collect();
        match names.split_last() {
            Some((last, rest)) if !rest.is_empty() => format!("{} {and} {last}", rest.join(", ")),
            _ => names.concat(),
        }
    }
}

/// The metadata a JPEG holds of its `Blocks`, each made to fit its segments (`jpeg_parts`).
struct JpegParts<'a> {
    exif: Option<Vec<u8>>,
    /// The bodies of the XMP segments.
    xmp: Vec<Vec<u8>>,
    irb: Option<&'a [u8]>,
    /// The pieces of the colour profile, at most 255: they are counted in a byte.
    icc: Vec<&'a [u8]>,
    /// What does not fit even so.
    left: LeftOut,
}

/// The EXIF, the bodies of the XMP segments and the Photoshop block a JPEG holds of `b`, each made
/// to fit its segments, and what does not fit even so.
fn jpeg_parts(b: &Blocks) -> JpegParts<'_> {
    let exif = b.exif.clone().and_then(crate::meta::fit_jpeg_exif);
    // Too large for one segment: the main packet and its extended part (`xmp_ext`).
    let xmp = b.xmp.as_deref().map(crate::meta_write::jpeg_xmp_segments).unwrap_or_default();
    let irb = b.irb.as_deref().filter(|x| x.len() <= 65533 - JPEG_PHOTOSHOP.len());
    let icc: Vec<&[u8]> = b.icc.as_deref().unwrap_or_default().chunks(65519).collect();
    let icc_fits = icc.len() <= 255;
    let left = LeftOut { exif: b.exif.is_some() && exif.is_none(), xmp: b.xmp.is_some() && xmp.is_empty(), iptc: b.irb.is_some() && irb.is_none(), icc: !icc_fits, ..Default::default() };
    JpegParts { exif, xmp, irb, icc: if icc_fits { icc } else { Vec::new() }, left }
}

/// What a JPEG written with `b` leaves out (`jpeg_parts`).
pub(crate) fn jpeg_left_out(b: &Blocks) -> LeftOut {
    jpeg_parts(b).left
}

/// After SOI (and the JFIF APP0, which must come first): APP1 "Exif", APP1 XMP and those of its
/// extended part, the profile in
/// APP2 "ICC_PROFILE" pieces of at most 65519 bytes, APP13 Photoshop with the IPTC, then the
/// comments of a JPEG original. EXIF, XMP or Photoshop block too big for one segment is made
/// smaller (`jpeg_parts`), or left out; so is a profile of more than 255 pieces.
fn jpeg_meta(file: Vec<u8>, b: &Blocks) -> Vec<u8> {
    if !file.starts_with(&[0xFF, 0xD8]) {
        return file;
    }
    let at = crate::jpeg_segments::segments(&file).first().filter(|&&(m, ..)| m == 0xE0).map_or(2, |&(_, _, end)| end);
    let mut out = file[..at].to_vec();
    let mut segment = |marker: u8, parts: &[&[u8]]| {
        let len: usize = 2 + parts.iter().map(|p| p.len()).sum::<usize>();
        out.extend([0xFF, marker]);
        out.extend((len as u16).to_be_bytes());
        for p in parts {
            out.extend_from_slice(p);
        }
    };
    let JpegParts { exif, xmp, irb, icc, .. } = jpeg_parts(b);
    if let Some(exif) = exif {
        segment(0xE1, &[b"Exif\0\0", &exif]);
    }
    for body in xmp {
        segment(0xE1, &[&body]);
    }
    for (i, piece) in icc.iter().enumerate() {
        segment(0xE2, &[b"ICC_PROFILE\0", &[i as u8 + 1, icc.len() as u8], piece]);
    }
    if let Some(irb) = irb {
        segment(0xED, &[JPEG_PHOTOSHOP, irb]);
    }
    // The comments of a JPEG written again as JPEG (#218).
    for c in b.jpeg_comments.iter().filter(|c| c.len() <= 65533) {
        segment(0xFE, &[c]);
    }
    out.extend_from_slice(&file[at..]);
    out
}

/// libwebp, lossy or lossless; metadata added by rewriting the container (`webp_meta`).
pub(crate) fn webp(img: &DynamicImage, o: &Options, b: &Blocks) -> Result<Vec<u8>, String> {
    let alpha = img.color().has_alpha();
    let (w, h) = (img.width(), img.height());
    let mut config = webp::WebPConfig::new().map_err(|()| "WebPConfig".to_string())?;
    config.lossless = o.webp_lossless as i32;
    config.method = o.webp_effort as i32;
    if o.webp_lossless {
        // In lossless mode "quality" is how hard it tries to compress.
        config.quality = o.webp_effort as f32 * 100.0 / 6.0;
        config.near_lossless = o.near_lossless as i32;
        config.exact = 1;
    } else {
        config.quality = o.webp_quality as f32;
        config.use_sharp_yuv = o.sharp_yuv as i32;
    }
    let file = if alpha { webp::Encoder::from_rgba(rgba8(img).as_raw(), w, h).encode_advanced(&config) } else { webp::Encoder::from_rgb(rgb8(img).as_raw(), w, h).encode_advanced(&config) };
    let file = file.map_err(|e| format!("{e:?}"))?;
    Ok(webp_meta(&file, w, h, alpha, b))
}

/// The libwebp file inside an extended container (VP8X) with ICCP, EXIF and XMP chunks.
fn webp_meta(file: &[u8], w: u32, h: u32, alpha: bool, b: &Blocks) -> Vec<u8> {
    let (exif, icc, xmp) = (b.exif.as_deref(), b.icc.as_deref(), b.xmp.as_deref());
    if exif.is_none() && icc.is_none() && xmp.is_none() || file.len() < 12 {
        return file.to_vec();
    }
    let mut chunks = Vec::new();
    let mut i = 12;
    while i + 8 <= file.len() {
        let id = &file[i..i + 4];
        let len = u32::from_le_bytes([file[i + 4], file[i + 5], file[i + 6], file[i + 7]]) as usize;
        let end = (i + 8 + len).min(file.len());
        if id != b"VP8X" {
            chunks.push((id, &file[i + 8..end]));
        }
        i += 8 + len + (len & 1);
    }
    let push = |out: &mut Vec<u8>, id: &[u8], data: &[u8]| {
        out.extend_from_slice(id);
        out.extend((data.len() as u32).to_le_bytes());
        out.extend_from_slice(data);
        if data.len() % 2 == 1 {
            out.push(0);
        }
    };
    let alpha = alpha || chunks.iter().any(|(id, _)| *id == b"ALPH");
    let flags = (if icc.is_some() { 0x20 } else { 0 }) | (if alpha { 0x10 } else { 0 }) | (if exif.is_some() { 0x08 } else { 0 }) | (if xmp.is_some() { 0x04 } else { 0 });
    let mut vp8x = vec![flags, 0, 0, 0];
    vp8x.extend_from_slice(&(w - 1).to_le_bytes()[..3]);
    vp8x.extend_from_slice(&(h - 1).to_le_bytes()[..3]);
    let mut body = b"WEBP".to_vec();
    push(&mut body, b"VP8X", &vp8x);
    if let Some(icc) = icc {
        push(&mut body, b"ICCP", icc);
    }
    for (id, data) in chunks {
        push(&mut body, id, data);
    }
    if let Some(exif) = exif {
        push(&mut body, b"EXIF", exif);
    }
    if let Some(xmp) = xmp {
        push(&mut body, b"XMP ", xmp);
    }
    let mut out = b"RIFF".to_vec();
    out.extend((body.len() as u32).to_le_bytes());
    out.extend(body);
    out
}

/// ravif (rav1e), with EXIF, colour profile and XMP (the last two through the copies of ravif and
/// avif-serialize in vendor/).
pub(crate) fn avif(img: &DynamicImage, o: &Options, b: &Blocks) -> Result<Vec<u8>, String> {
    let e = avif_encoder(o, b);
    let (w, h) = (img.width() as usize, img.height() as usize);
    // Our bytes seen as ravif's pixels, without a copy (audit 28/11, R7).
    use rgb::FromSlice;
    let r = if img.color().has_alpha() {
        let px = rgba8(img);
        e.encode_rgba(ravif::Img::new((**px).as_rgba(), w, h))
    } else {
        let px = rgb8(img);
        e.encode_rgb(ravif::Img::new((**px).as_rgb(), w, h))
    };
    r.map(|r| r.avif_file).map_err(|e| e.to_string())
}

/// ravif's encoder with the options and the metadata of `o` and `b`.
fn avif_encoder(o: &Options, b: &Blocks) -> ravif::Encoder<'static> {
    let mut e = ravif::Encoder::new()
        .with_quality(o.avif_quality as f32)
        .with_alpha_quality(o.avif_alpha_quality as f32)
        .with_speed(o.avif_speed)
        .with_bit_depth(if o.avif_ten_bit { ravif::BitDepth::Ten } else { ravif::BitDepth::Eight })
        .with_internal_color_model(if o.avif_rgb { ravif::ColorModel::RGB } else { ravif::ColorModel::YCbCr });
    if let Some(exif) = &b.exif {
        e = e.with_exif(exif.clone());
    }
    if let Some(icc) = &b.icc {
        e = e.with_icc_profile(icc.clone());
    }
    if let Some(xmp) = &b.xmp {
        e = e.with_xmp(xmp.clone());
    }
    e
}

/// `tiff` with the chosen compression; the colour profile as tag 34675, XMP as 700, IPTC as
/// 33723 and the Photoshop block as 34377, EXIF in the main directory and in Exif and GPS
/// directories of their own (written first, the image links them).
pub(crate) fn tiff(img: &DynamicImage, o: &Options, b: &Blocks, out: &mut Cursor<Vec<u8>>) -> tiff::TiffResult<()> {
    use tiff::encoder::{Compression, DeflateLevel, Predictor, TiffEncoder, colortype};
    let compression = match o.tiff {
        TiffCompression::None => Compression::Uncompressed,
        TiffCompression::Lzw => Compression::Lzw,
        TiffCompression::DeflateFast => Compression::Deflate(DeflateLevel::Fast),
        TiffCompression::Deflate => Compression::Deflate(DeflateLevel::Balanced),
        TiffCompression::DeflateBest => Compression::Deflate(DeflateLevel::Best),
        TiffCompression::PackBits => Compression::Packbits,
    };
    let compressed = !matches!(o.tiff, TiffCompression::None | TiffCompression::PackBits);
    let predictor = if o.tiff_predictor && compressed { Predictor::Horizontal } else { Predictor::None };
    let mut enc = TiffEncoder::new(out)?.with_compression(compression).with_predictor(predictor);
    let (w, h) = (img.width(), img.height());
    let fields = b.exif.as_deref().map(crate::meta_write::tiff_fields).unwrap_or_default();
    let exif_at = sub_directory(&mut enc, &fields, Dir::Exif)?;
    let gps_at = sub_directory(&mut enc, &fields, Dir::Gps)?;
    let mut main: Vec<(u16, Type, Vec<u8>)> = fields.into_iter().filter(|f| f.0 == Dir::Main).map(|(_, t, ty, v)| (t, ty, v)).collect();
    main.extend(exif_at.map(|at| (34665, Type::LONG, at.to_ne_bytes().to_vec())));
    main.extend(gps_at.map(|at| (34853, Type::LONG, at.to_ne_bytes().to_vec())));
    // The original's density, wherever it came from, in place of the EXIF's.
    if let Some(d) = b.density {
        main.retain(|f| !crate::encode::density::TAGS.contains(&f.0));
        main.extend(crate::encode::density::tiff_fields(d));
    }
    main.extend(b.icc.clone().map(|v| (34675, Type::UNDEFINED, v)));
    main.extend(b.xmp.clone().map(|v| (700, Type::BYTE, v)));
    // IPTC as LONGs, as Photoshop writes it: its bytes in their order, padded to a multiple of 4.
    let (iim, irb) = match b.irb.as_deref().and_then(crate::meta_write::tiff_iptc) {
        Some((iim, irb)) => (Some(iim), Some(irb)),
        None => (None, b.irb.clone()),
    };
    main.extend(iim.map(|v| (33723, Type::LONG, v)));
    main.extend(irb.map(|v| (34377, Type::BYTE, v)));
    // What the fourth channel is: transparency apart from the colours (2, unassociated), as `image`
    // keeps it. Without it a reader only knows that there is one more channel (TIFEX).
    if matches!(img, DynamicImage::ImageRgba8(_) | DynamicImage::ImageRgba16(_)) {
        main.push((tiff::tags::Tag::ExtraSamples.to_u16(), Type::SHORT, tiff::tags::ExtraSamples::UnassociatedAlpha.to_u16().to_ne_bytes().to_vec()));
    }
    macro_rules! write {
        ($c:ty, $data:expr) => {{
            let mut image = enc.new_image::<$c>(w, h)?;
            entries(image.encoder(), main.iter().map(|(t, ty, v)| (*t, *ty, v.as_slice())))?;
            image.write_data($data)
        }};
    }
    match img {
        DynamicImage::ImageRgb16(i) => write!(colortype::RGB16, i.as_raw()),
        DynamicImage::ImageRgba16(i) => write!(colortype::RGBA16, i.as_raw()),
        DynamicImage::ImageLuma16(i) => write!(colortype::Gray16, i.as_raw()),
        DynamicImage::ImageLuma8(i) => write!(colortype::Gray8, i.as_raw()),
        DynamicImage::ImageRgba8(i) => write!(colortype::RGBA8, i.as_raw()),
        DynamicImage::ImageRgb8(i) => write!(colortype::RGB8, i.as_raw()),
        i => write!(colortype::RGB8, i.to_rgb8().as_raw()),
    }
}

type Tiff<'a> = tiff::encoder::TiffEncoder<&'a mut Cursor<Vec<u8>>>;

/// An EXIF directory of its own (Exif or GPS) with its fields, written before the image; where
/// it starts, `None` without fields.
fn sub_directory(enc: &mut Tiff, fields: &[(Dir, u16, Type, Vec<u8>)], which: Dir) -> tiff::TiffResult<Option<u32>> {
    let mut list = fields.iter().filter(|f| f.0 == which).map(|(_, t, ty, v)| (*t, *ty, v.as_slice())).peekable();
    if list.peek().is_none() {
        return Ok(None);
    }
    let mut d = enc.extra_directory()?;
    entries(&mut d, list)?;
    Ok(Some(d.finish_with_offsets()?.offset))
}

/// Fields of a directory from their bytes (in this machine's order, as the encoder writes); a
/// field the encoder had already set (sizes, resolution) is replaced.
fn entries<'a>(d: &mut tiff::encoder::DirectoryEncoder<&mut Cursor<Vec<u8>>, tiff::encoder::TiffKindStandard>, list: impl Iterator<Item = (u16, Type, &'a [u8])>) -> tiff::TiffResult<()> {
    let mut dir = tiff::Directory::empty();
    for (tag, ty, bytes) in list {
        dir.extend([(tiff::tags::Tag::Unknown(tag), d.write_entry_bytes(ty, bytes)?)]);
    }
    d.extend_from(&dir);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The AVIF of `img` as it was made before R7: ravif's encoder given a copy of the pixels in
    /// its own type.
    fn avif_from_a_copy(img: &DynamicImage, o: &Options, b: &Blocks) -> Vec<u8> {
        let e = avif_encoder(o, b);
        let (w, h) = (img.width() as usize, img.height() as usize);
        let r = if img.color().has_alpha() {
            let px: Vec<ravif::RGBA8> = img.to_rgba8().pixels().map(|p| ravif::RGBA8::new(p[0], p[1], p[2], p[3])).collect();
            e.encode_rgba(ravif::Img::new(&px[..], w, h))
        } else {
            let px: Vec<ravif::RGB8> = img.to_rgb8().pixels().map(|p| ravif::RGB8::new(p[0], p[1], p[2])).collect();
            e.encode_rgb(ravif::Img::new(&px[..], w, h))
        };
        r.unwrap().avif_file
    }

    /// The AVIF written is the same, byte for byte, as the one made from a copy of the pixels
    /// (audit 28/11, R7): pictures in colour, opaque with an alpha channel, with transparent
    /// pixels, in greys (turned into RGB first), in 8 and 10 bits, YCbCr and RGB, with EXIF,
    /// colour profile and XMP.
    #[test]
    fn avif_same_bytes_as_from_a_copy() {
        let (w, h) = (37, 23);
        let rgb = DynamicImage::ImageRgb8(RgbImage::from_fn(w, h, |x, y| image::Rgb([(x * 7) as u8, (y * 11) as u8, (x * y) as u8])));
        let opaque = DynamicImage::ImageRgba8(RgbaImage::from_fn(w, h, |x, y| image::Rgba([(y * 9) as u8, (x * 5) as u8, (x + y) as u8, 255])));
        let alpha = |x: u32, y: u32| if x < 10 { 0 } else if y < 8 { 255 } else { (x * 6) as u8 };
        let clear = DynamicImage::ImageRgba8(RgbaImage::from_fn(w, h, |x, y| image::Rgba([(x * 3) as u8, (y * 10) as u8, 77, alpha(x, y)])));
        let grey = DynamicImage::ImageLuma8(image::GrayImage::from_fn(w, h, |x, y| image::Luma([(x * y) as u8])));
        let b = Blocks { exif: Some(b"II*\x00\x08\x00\x00\x00\x00\x00\x00\x00\x00\x00".to_vec()), icc: Some(b"bytes to carry".to_vec()), xmp: Some(b"<x:xmpmeta/>".to_vec()), ..Blocks::default() };
        for img in [&rgb, &opaque, &clear, &grey] {
            for (ten, model) in [(false, false), (true, false), (false, true), (true, true)] {
                let o = Options { avif_speed: 10, avif_ten_bit: ten, avif_rgb: model, ..Options::default() };
                assert!(avif(img, &o, &b).unwrap() == avif_from_a_copy(img, &o, &b), "{:?}, ten bits {ten}, RGB {model}", img.color());
            }
        }
    }

    /// Where `jpeg_meta` puts the metadata in `file` (here a comment, the last thing it writes):
    /// the place of its segment, `None` if it is not there.
    fn placed(file: &[u8]) -> Option<usize> {
        let b = Blocks { jpeg_comments: vec![b"c".to_vec()], ..Blocks::default() };
        let out = jpeg_meta(file.to_vec(), &b);
        let comment = [0xFF, 0xFE, 0, 3, b'c'];
        let at = out.windows(comment.len()).position(|w| w == comment)?;
        assert_eq!([&out[..at], &out[at + comment.len()..]].concat(), file, "the file around it changed");
        Some(at)
    }

    /// What `jpeg_meta` does with the files it may be given (audit 3.17): after SOI, or after a
    /// JFIF APP0 right after SOI, whatever follows; nothing in a file that does not start with SOI.
    #[test]
    fn jpeg_meta_after_soi_and_app0() {
        let app0 = [0xFF, 0xE0, 0, 4, 1, 2];
        let rest = [0xFF, 0xDB, 0, 2, 0xFF, 0xDA, 0, 2];
        assert_eq!(placed(&[&[0xFF, 0xD8][..], &app0, &rest].concat()), Some(8));
        assert_eq!(placed(&[&[0xFF, 0xD8][..], &rest].concat()), Some(2));
        assert_eq!(placed(&[0xFF, 0xD8]), Some(2));
        // An APP0 that is not the first segment, an empty APP0.
        assert_eq!(placed(&[&[0xFF, 0xD8][..], &rest[..4], &app0].concat()), Some(2));
        assert_eq!(placed(&[0xFF, 0xD8, 0xFF, 0xE0, 0, 2]), Some(6));
        assert_eq!(placed(&[0xFF, 0xD8, 0xFF, 0xE0, 0, 2, 9]), Some(6));
        let not_jpeg = [0, 0, 0xFF, 0xE0, 0, 2];
        assert_eq!(jpeg_meta(not_jpeg.to_vec(), &Blocks { jpeg_comments: vec![b"c".to_vec()], ..Blocks::default() }), not_jpeg);
    }

    /// An APP0 cut by the end of the file, or whose length (0 or 1) cannot hold itself, is not
    /// passed over: the metadata go right after SOI. It panicked, or put them between the APP0
    /// marker and its length. Its only files are libjpeg-turbo's, which never writes one.
    #[test]
    fn jpeg_meta_with_a_broken_app0() {
        let soi_app0 = [0xFF, 0xD8, 0xFF, 0xE0];
        for after in [&[][..], &[0], &[0, 16, 1], &[0, 0, 1, 2], &[0, 1, 1, 2]] {
            let file = [&soi_app0[..], after].concat();
            assert_eq!(std::panic::catch_unwind(|| placed(&file)).ok(), Some(Some(2)), "{file:?}");
        }
    }

    /// Audit N14.4: a colour profile of more than 255 pieces has no place in a JPEG, whose pieces are
    /// counted in a byte: it is left out, rather than written with numbers that begin again.
    #[test]
    fn a_profile_too_large_for_a_jpeg_is_left_out() {
        let pieces = |len: usize| {
            let b = Blocks { icc: Some(vec![7; len]), ..Blocks::default() };
            let out = jpeg_meta(vec![0xFF, 0xD8, 0xFF, 0xD9], &b);
            let icc = crate::jpeg_segments::segments(&out).into_iter().filter(|&(m, s, e)| m == 0xE2 && out[s + 4..e].starts_with(b"ICC_PROFILE\0")).count();
            (icc, jpeg_left_out(&b).any())
        };
        assert_eq!(pieces(255 * 65519), (255, false));
        assert_eq!(pieces(255 * 65519 + 1), (0, true));
    }
}
