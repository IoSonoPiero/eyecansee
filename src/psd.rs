//! A PSD saved over itself after a turn or "Rotate and crop", written by ImageMagick with the colour
//! profile, EXIF and XMP of the original. Always flattened: tried on 12 sample PSDs,
//! ImageMagick drops text, effects, smart objects, masks, vectors, fills, groups and notes, and no
//! free program does better. A "simple" PSD (RGB, 8 bit, at most one layer of plain pixels) loses
//! nothing; for the others the confirmation warns that they will be flattened (asked by the user).

use image::DynamicImage;
#[cfg(feature = "magick")]
use image::metadata::Orientation;

/// Extra blocks of a layer that change nothing ImageMagick would lose: unicode name, id, blending
/// switches, colour tag, protection, sheet and metadata settings.
const HARMLESS: [&[u8; 4]; 13] = [b"luni", b"lyid", b"clbl", b"infx", b"knko", b"lspf", b"lclr", b"shmd", b"fxrp", b"iOpa", b"brst", b"tsly", b"cust"];
/// Blocks of the whole file that would be lost: notes, linked files.
const LOST: [&[u8; 4]; 5] = [b"Anno", b"lnk2", b"lnk3", b"lnkD", b"lnkE"];

pub fn is_psd(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, e)| e.eq_ignore_ascii_case("psd"))
}

/// Can a PSD be written at all in this build? Also on Windows before the additional formats are
/// downloaded: Save is offered, and says they are missing (`decode::MAGICK_MISSING`), with the
/// download in the menu bar (`magick_addon`), rather than leaving it out without a word.
pub fn writable() -> bool {
    cfg!(feature = "magick")
}

/// What a PSD holds, as far as saving it again is concerned.
#[derive(Default)]
struct Info {
    simple: bool,
    icc: Option<Vec<u8>>,
    exif: Option<Vec<u8>>,
    xmp: Option<Vec<u8>>,
    /// The resources a Photoshop block of another file holds too: IPTC (1028), copyright flag
    /// (1034), URL (1035), IPTC digest (1061).
    irb: Vec<u8>,
    /// The resolution info (1005), resource and all: for a file converted from it (`density`).
    resolution: Vec<u8>,
}

/// Resources kept in the Photoshop block of a saved PSD, or of a file converted from it.
const KEEP: [u16; 4] = [1028, 1034, 1035, 1061];

/// Colour profile, EXIF, XMP and Photoshop block (with the IPTC) of a PSD, for a file converted
/// from it; `None` if it is not a PSD.
pub fn metadata(bytes: &[u8]) -> Option<crate::meta_write::Extra> {
    if !bytes.starts_with(b"8BPS") {
        return None;
    }
    let i = read(bytes)?;
    let irb = [i.irb, i.resolution].concat();
    Some(crate::meta_write::Extra { xmp: i.xmp, irb: (!irb.is_empty()).then_some(irb), icc: i.icc, exif: i.exif })
}

/// Format, size and colour from the 26 bytes of the header (PSD, or PSB its big version), for
/// the metadata panel; the colour only for the RGB and greyscale modes, the panel has no names
/// for the others (CMYK, Lab, indexed…). `None` if it is not one.
pub fn header(bytes: &[u8]) -> Option<crate::decode::Header> {
    let h = bytes.get(..26).filter(|h| h.starts_with(b"8BPS"))?;
    let be16 = |at: usize| u16::from_be_bytes([h[at], h[at + 1]]);
    let be32 = |at: usize| u32::from_be_bytes([h[at], h[at + 1], h[at + 2], h[at + 3]]);
    let format = match be16(4) {
        1 => "PSD",
        2 => "PSB",
        _ => return None,
    };
    let (channels, bits) = (be16(12), be16(22));
    let color = match be16(24) {
        3 => Some(crate::decode::Color { rgb: true, alpha: channels > 3, bits }),
        1 => Some(crate::decode::Color { rgb: false, alpha: channels > 1, bits }),
        _ => None,
    };
    Some(crate::decode::Header { format: format.into(), size: [be32(18), be32(14)], color })
}

/// Can this PSD be saved over itself without losing anything but pixels it does not have?
pub fn simple(bytes: &[u8]) -> bool {
    read(bytes).is_some_and(|i| i.simple)
}

/// Big-endian reader over the file; `None` past its end (a broken file is not simple).
struct Cur<'a> {
    b: &'a [u8],
    i: usize,
}

impl<'a> Cur<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let s = self.b.get(self.i..self.i.checked_add(n)?)?;
        self.i += n;
        Some(s)
    }
    fn u16(&mut self) -> Option<u16> {
        self.take(2).map(|s| u16::from_be_bytes([s[0], s[1]]))
    }
    fn u32(&mut self) -> Option<usize> {
        self.take(4).map(|s| u32::from_be_bytes([s[0], s[1], s[2], s[3]]) as usize)
    }
}

/// How many layers a PSD or PSB holds besides its composite image, from the lengths of its
/// sections and nothing decoded (`thumb_memory`: each one is decoded too). `None` if it is not one.
pub fn layers(bytes: &[u8]) -> Option<u32> {
    let mut c = Cur { b: bytes, i: 0 };
    let head = c.take(26)?;
    if &head[..4] != b"8BPS" {
        return None;
    }
    let big = u16::from_be_bytes([head[4], head[5]]) == 2;
    for _ in 0..2 {
        let n = c.u32()?;
        c.take(n)?;
    }
    // In a PSB the lengths of the layer sections, and of some blocks, take 8 bytes.
    let long = |c: &mut Cur| if big { c.u32().zip(c.u32()).and_then(|(hi, lo)| usize::try_from(((hi as u64) << 32) | lo as u64).ok()) } else { c.u32() };
    let count = |c: &mut Cur| c.u16().map(|n| u32::from(n.cast_signed().unsigned_abs()));
    let section = long(&mut c)?;
    let end = c.i.saturating_add(section);
    if section == 0 {
        return Some(0);
    }
    if long(&mut c)? > 0 {
        return count(&mut c);
    }
    // Photoshop keeps the layers of a 16- or 32-bit file in a block after the global mask.
    let mask = c.u32()?;
    c.take(mask)?;
    while c.i + 12 <= end {
        let (sign, key) = (c.take(4)?, c.take(4)?);
        if sign != b"8BIM" && sign != b"8B64" {
            break;
        }
        if matches!(key, b"Lr16" | b"Lr32" | b"Layr") {
            long(&mut c)?;
            return count(&mut c);
        }
        let n = if big && matches!(key, b"LMsk" | b"Mt16" | b"Mt32" | b"Mtrn" | b"Alph" | b"FMsk" | b"lnk2" | b"FEid" | b"FXid" | b"PxSD") { long(&mut c)? } else { c.u32()? };
        c.take(n)?;
    }
    Some(0)
}

/// An image resource: its number and its data.
fn resource(c: &mut Cur) -> Option<(u16, Vec<u8>)> {
    c.take(4)?;
    let id = c.u16()?;
    let name = *c.take(1)?.first()? as usize;
    c.take(name + (name + 1) % 2)?;
    let size = c.u32()?;
    let data = c.take(size)?.to_vec();
    c.take(size % 2)?;
    Some((id, data))
}

/// Header, image resources, layers and the blocks after them (Adobe's PSD specification).
fn read(bytes: &[u8]) -> Option<Info> {
    let mut c = Cur { b: bytes, i: 0 };
    let head = c.take(26)?;
    // Signature, version 1 (2 is PSB), RGB at 8 bit: what EyeCanSee decodes and writes back.
    let (version, depth, mode) = (u16::from_be_bytes([head[4], head[5]]), u16::from_be_bytes([head[22], head[23]]), u16::from_be_bytes([head[24], head[25]]));
    let mut info = Info::default();
    let n = c.u32()?;
    c.take(n)?;
    let end = c.u32()? + c.i;
    let mut whole = true;
    while c.i < end {
        // One that cannot be read, or that goes past the section (but for its padding): those
        // before it stay.
        let Some((id, data)) = resource(&mut c).filter(|(_, data)| c.i - data.len() % 2 <= end) else {
            whole = false;
            break;
        };
        match id {
            1039 => info.icc = Some(data),
            1058 => info.exif = Some(data),
            1060 => info.xmp = Some(data),
            1005 => info.resolution = crate::meta_write::resource(id, &data),
            id if KEEP.contains(&id) => info.irb.extend(crate::meta_write::resource(id, &data)),
            _ => {}
        }
    }
    // A PSB (version 2) has 8-byte lengths in the layers: not read, its resources are enough.
    // Layers that cannot be walked make the file not simple; the resources read stay (#219).
    let layers_ok = whole && version == 1 && layers_simple(&mut c).unwrap_or(false);
    info.simple = &head[..4] == b"8BPS" && version == 1 && depth == 8 && mode == 3 && layers_ok;
    Some(info)
}

/// The layer and mask section: at most one layer, of pixels, without a mask; nothing lost in the
/// blocks after it.
fn layers_simple(c: &mut Cur) -> Option<bool> {
    let section = c.u32()?;
    if section == 0 {
        return Some(true);
    }
    let end = c.i + section;
    let info_len = c.u32()?;
    let info_end = c.i + info_len;
    if info_len > 0 {
        let count = c.u16()? as i16;
        if count.unsigned_abs() > 1 {
            return Some(false);
        }
        if count != 0 && !layer_simple(c)? {
            return Some(false);
        }
    }
    c.i = info_end;
    // Older files end the section here, without the global mask nor blocks.
    if c.i + 4 > end {
        return Some(true);
    }
    let global_mask = c.u32()?;
    c.take(global_mask)?;
    while c.i + 12 <= end {
        let (sig, key, size) = (c.take(4)?, c.take(4)?, c.u32()?);
        if sig != b"8BIM" && sig != b"8B64" {
            break;
        }
        if LOST.iter().any(|k| *k == key) {
            return Some(false);
        }
        c.take(size)?;
    }
    Some(true)
}

/// One layer record: no mask, only harmless extra blocks.
fn layer_simple(c: &mut Cur) -> Option<bool> {
    c.take(16)?;
    let channels = c.u16()? as usize;
    c.take(6 * channels + 12)?;
    let extra = c.u32()?;
    let end = c.i + extra;
    let mask = c.u32()?;
    if mask > 0 {
        return Some(false);
    }
    let ranges = c.u32()?;
    c.take(ranges)?;
    let name = *c.take(1)?.first()? as usize;
    c.take((1 + name).div_ceil(4) * 4 - 1)?;
    while c.i + 12 <= end {
        let (sig, key, size) = (c.take(4)?, c.take(4)?, c.u32()?);
        if (sig != b"8BIM" && sig != b"8B64") || !HARMLESS.iter().any(|k| *k == key) {
            return Some(false);
        }
        c.take(size)?;
    }
    c.i = end;
    Some(true)
}

/// `img` as a PSD, with the resolution, colour profile (an RGB one), EXIF (now upright, sizes of `img`, no thumbnail), XMP
/// (made to fit, `xmp::fit`) and IPTC of `original`. The result is checked to be a PSD
/// (ImageMagick may write another format without saying so). `cut`: `img` is a part of the original,
/// and no picture of the whole goes with it (`Original::edited`). `turn`: how `img` was turned from it
/// (upside down, the Photo Sphere tags go, #188).
#[cfg(feature = "magick")]
pub fn encode_turned(img: &DynamicImage, original: &[u8], turn: crate::transform::Turn, cut: bool) -> Result<Vec<u8>, String> {
    // The door to ImageMagick first: without it nothing to prepare.
    crate::decode::magick_init()?;
    let info = read(original).unwrap_or_default();
    // Opaque stays without an alpha channel, as the original was.
    // Told and made without copying a picture whose pixels are already those (audit 3.11).
    let opaque = !img.color().has_alpha() || img.as_rgba8().map_or_else(|| img.to_rgba8().pixels().all(|p| p[3] == 255), |i| i.pixels().all(|p| p[3] == 255));
    let img = match (opaque, img) {
        (true, DynamicImage::ImageRgb8(_)) | (false, DynamicImage::ImageRgba8(_)) => std::borrow::Cow::Borrowed(img),
        (true, _) => std::borrow::Cow::Owned(DynamicImage::ImageRgb8(img.to_rgb8())),
        (false, _) => std::borrow::Cow::Owned(DynamicImage::ImageRgba8(img.to_rgba8())),
    };
    let mut png = Vec::new();
    img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).map_err(|e| e.to_string())?;
    let mut wand = magick_rust::MagickWand::new();
    wand.read_image_blob(&png).map_err(|e| e.to_string())?;
    // Only with pixels of its colour space, as in the other formats (`encode::profile_fits`).
    let icc = if cut { info.icc.and_then(crate::encode::whole_profile) } else { info.icc };
    if let Some(icc) = icc.filter(|p| crate::encode::profile_fits(p, false)) {
        wand.profile_image("icc", icc.as_slice()).map_err(|e| e.to_string())?;
    }
    if let Some(d) = crate::encode::density::read(&[], None, Some(&info.resolution)) {
        // ImageMagick writes the resolution of the picture it holds, not that of the block below.
        // ponytail: a quarter turn is told by the sizes exchanged; turned and cut, only a resolution
        // not the same across and down (rare) would ask for more.
        let turned = header(original).is_some_and(|h| h.size[0] != h.size[1] && h.size == [img.height(), img.width()]);
        let d = if turned { d.swapped() } else { d };
        let per = |(n, d): crate::encode::density::Ratio| f64::from(n) / f64::from(d);
        // The unit first: changing it converts the resolution there is.
        wand.set_image_units(if d.unit == crate::encode::density::Unit::Cm { magick_rust::ResolutionType::PixelsPerCentimeter } else { magick_rust::ResolutionType::PixelsPerInch }).map_err(|e| e.to_string())?;
        wand.set_image_resolution(per(d.x), per(d.y)).map_err(|e| e.to_string())?;
    }
    // In a PSD ImageMagick writes only the image resources it gets as one "8bim" block (tried:
    // "exif" and "xmp" profiles were dropped), so EXIF and XMP go back as resources 1058 and 1060.
    // The IPTC and the resources that go with it come first, as Photoshop writes them.
    let mut resources = if cut { crate::meta_write::irb_without_pictures(&info.irb).unwrap_or_default() } else { info.irb };
    if let Some(mut exif) = if cut { info.exif.as_deref().and_then(crate::meta::exif_of_fields) } else { info.exif } {
        let _ = Orientation::remove_from_exif_chunk(&mut exif);
        crate::meta::fit_exif(&mut exif, img.width(), img.height());
        resources.extend(crate::meta_write::resource(1058, &exif));
    }
    let (w, h) = (img.width(), img.height());
    let own = if cut || turn.upside_down() { info.xmp.as_deref().map(crate::xmp::without_pano) } else { info.xmp };
    if let Some(xmp) = if cut { crate::xmp::fit_edited(own.as_deref(), w, h, (None, &[]), None, false) } else { crate::xmp::fit(own.as_deref(), w, h, None) } {
        resources.extend(crate::meta_write::resource(1060, &xmp));
    }
    if !resources.is_empty() {
        wand.profile_image("8bim", resources.as_slice()).map_err(|e| e.to_string())?;
    }
    // Otherwise ImageMagick writes its own, undefined (0), into the EXIF orientation of the file.
    wand.set_image_orientation(magick_rust::OrientationType::TopLeft).map_err(|e| e.to_string())?;
    let out = wand.write_image_blob("PSD").map_err(|e| e.to_string())?;
    if !out.starts_with(b"8BPS") {
        return Err("ImageMagick did not write a PSD".into());
    }
    Ok(out)
}

#[cfg(not(feature = "magick"))]
pub fn encode_turned(_: &DynamicImage, _: &[u8], _: crate::transform::Turn, _: bool) -> Result<Vec<u8>, String> {
    Err("ImageMagick: not included in this build".into())
}

/// `encode_turned` of a picture not turned.
#[cfg(test)]
pub fn encode(img: &DynamicImage, original: &[u8], cut: bool) -> Result<Vec<u8>, String> {
    encode_turned(img, original, Default::default(), cut)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A PSB (version 2): its resources as a PSD's, its layers with 8-byte lengths not read.
    #[test]
    fn psb_metadata() {
        let mut f = b"8BPS".to_vec();
        f.extend(2u16.to_be_bytes());
        f.extend([0; 6]);
        f.extend(3u16.to_be_bytes());
        f.extend([0, 0, 0, 48, 0, 0, 0, 64, 0, 8, 0, 3]);
        f.extend(0u32.to_be_bytes());
        let xmp = b"<x:xmpmeta/>";
        let mut res = b"8BIM".to_vec();
        res.extend(1060u16.to_be_bytes());
        res.extend([0, 0]);
        res.extend((xmp.len() as u32).to_be_bytes());
        res.extend(xmp);
        f.extend((res.len() as u32).to_be_bytes());
        f.extend(res);
        f.extend(0u64.to_be_bytes());
        let m = metadata(&f).unwrap();
        assert_eq!(m.xmp.as_deref(), Some(&xmp[..]));
        assert!(!simple(&f));
    }

    /// A resource that goes past the end of its section or of the file: those before it are kept (a
    /// file converted from it lost its colours, EXIF and XMP), and the file is not simple.
    #[test]
    fn resources_before_a_broken_one_are_kept() {
        let resource = |id: u16, said: u32, data: &[u8]| [&b"8BIM"[..], &id.to_be_bytes(), &[0, 0], &said.to_be_bytes(), data].concat();
        let xmp = b"<x:xmpmeta/>";
        let good = resource(1060, xmp.len() as u32, xmp);
        let file = |after: &[u8]| {
            let mut f = b"8BPS".to_vec();
            f.extend(1u16.to_be_bytes());
            f.extend([0; 6]);
            f.extend(3u16.to_be_bytes());
            f.extend([0, 0, 0, 48, 0, 0, 0, 64, 0, 8, 0, 3]);
            f.extend(0u32.to_be_bytes());
            f.extend(((good.len() + after.len()) as u32).to_be_bytes());
            f.extend(&good);
            f.extend(after);
            // No layers, then the pixels, long enough for the resource past its section.
            f.extend([0; 400]);
            f
        };
        assert!(simple(&file(&[])));
        for (what, said) in [("past the file", 1 << 20), ("past the section", 100)] {
            let f = file(&resource(1058, said, &[1, 2]));
            let m = metadata(&f).expect(what);
            assert_eq!((m.xmp.as_deref(), m.exif), (Some(&xmp[..]), None), "{what}");
            assert!(!simple(&f), "{what}");
        }
    }

    /// A PSD by hand: one layer with the extra blocks `keys`, or `layers` empty layers.
    fn psd(layers: i16, keys: &[&[u8; 4]], mask: bool) -> Vec<u8> {
        let mut layer = vec![0u8; 16];
        layer.extend(3u16.to_be_bytes());
        layer.extend([0u8; 18]);
        layer.extend(b"8BIMnorm");
        layer.extend([255, 0, 0, 0]);
        let mut extra = Vec::new();
        extra.extend(if mask { 20u32 } else { 0 }.to_be_bytes());
        if mask {
            extra.extend([0u8; 20]);
        }
        extra.extend(0u32.to_be_bytes());
        extra.extend([1, b'a', 0, 0]);
        for k in keys {
            extra.extend(b"8BIM");
            extra.extend(*k);
            extra.extend(4u32.to_be_bytes());
            extra.extend([0u8; 4]);
        }
        layer.extend((extra.len() as u32).to_be_bytes());
        layer.extend(extra);
        let mut info = layers.to_be_bytes().to_vec();
        for _ in 0..layers {
            info.extend(&layer);
        }
        let mut section = (info.len() as u32).to_be_bytes().to_vec();
        section.extend(info);
        section.extend(0u32.to_be_bytes());
        let mut out = b"8BPS".to_vec();
        out.extend(1u16.to_be_bytes());
        out.extend([0u8; 6]);
        out.extend(3u16.to_be_bytes());
        out.extend(4u32.to_be_bytes());
        out.extend(4u32.to_be_bytes());
        out.extend(8u16.to_be_bytes());
        out.extend(3u16.to_be_bytes());
        out.extend(0u32.to_be_bytes());
        out.extend(0u32.to_be_bytes());
        out.extend((section.len() as u32).to_be_bytes());
        out.extend(section);
        out
    }

    #[test]
    fn which_are_simple() {
        assert!(simple(&psd(1, &[b"luni", b"lyid"], false)));
        assert!(simple(&psd(0, &[], false)));
        assert!(!simple(&psd(2, &[], false)), "two layers");
        assert!(!simple(&psd(1, &[b"TySh"], false)), "text");
        assert!(!simple(&psd(1, &[b"lfx2"], false)), "effects");
        assert!(!simple(&psd(1, &[b"SoLd"], false)), "smart object");
        assert!(!simple(&psd(1, &[], true)), "mask");
        assert!(!simple(b"8BPS"), "broken");
        assert!(is_psd("a/B.PSD") && !is_psd("x.psb"));
    }

    /// Written by ImageMagick: a PSD, simple, decoded back with the same size and colours.
    #[cfg(feature = "magick")]
    #[test]
    fn written_back() {
        let img = DynamicImage::ImageRgb8(image::RgbImage::from_fn(30, 20, |x, _| image::Rgb([(x * 8) as u8, 100, 200])));
        let out = encode(&img, &psd(1, &[], false), false).unwrap();
        assert!(simple(&out));
        let back = crate::decode::decode_full(&out, "x.psd").unwrap().to_rgb8();
        assert_eq!(back.dimensions(), (30, 20));
        assert_eq!(back.get_pixel(10, 5), img.to_rgb8().get_pixel(10, 5));
    }

    /// Saved with ImageMagick: IPTC kept, EXIF upright (1, not 0) with the new sizes.
    #[cfg(feature = "magick")]
    #[test]
    fn written_back_with_metadata() {
        let iim = crate::xmp::tests::iim(&[(80, "Ann")]);
        let mut exif = Vec::new();
        let mut w = exif::experimental::Writer::new();
        let fields = [
            exif::Field { tag: exif::Tag::Orientation, ifd_num: exif::In::PRIMARY, value: exif::Value::Short(vec![1]) },
            exif::Field { tag: exif::Tag::PixelXDimension, ifd_num: exif::In::PRIMARY, value: exif::Value::Long(vec![4]) },
        ];
        fields.iter().for_each(|f| w.push_field(f));
        w.write(&mut std::io::Cursor::new(&mut exif), false).unwrap();
        let resources = [crate::meta_write::resource(1028, &iim), crate::meta_write::resource(1058, &exif), crate::meta_write::resource(1036, &[1; 8])].concat();
        let mut file = psd(1, &[], false);
        file.splice(30..34, [&(resources.len() as u32).to_be_bytes()[..], &resources].concat());
        let img = DynamicImage::ImageRgb8(image::RgbImage::new(30, 20));
        let out = encode(&img, &file, false).unwrap();
        let back = metadata(&out).unwrap();
        assert_eq!(back.irb.as_deref().and_then(crate::meta_write::iim), Some(iim.as_slice()));
        let e = exif::Reader::new().read_raw(back.exif.unwrap()).unwrap();
        assert_eq!(e.get_field(exif::Tag::Orientation, exif::In::PRIMARY).unwrap().value.get_uint(0), Some(1));
        assert_eq!(e.get_field(exif::Tag::PixelXDimension, exif::In::PRIMARY).unwrap().value.get_uint(0), Some(30));
    }

    /// `psd(1, …)` with these image resources.
    #[cfg(feature = "magick")]
    fn with_resources(resources: &[u8]) -> Vec<u8> {
        let mut file = psd(1, &[], false);
        file.splice(30..34, [&(resources.len() as u32).to_be_bytes()[..], resources].concat());
        file
    }

    /// Audit E30b.3, E30.d2: a PSD saved over itself, or turned, or cut, keeps its resolution (it
    /// became 72 dpi, and the picture another size on paper). One turned a quarter exchanges the
    /// resolution across and down.
    #[cfg(feature = "magick")]
    #[test]
    fn written_back_with_its_resolution() {
        use crate::encode::density::{Density, Unit};
        // Dots per inch, as a number of 65536ths, its unit, that of the width.
        let axis = |dpi: u32| [&(dpi << 16).to_be_bytes()[..], &[0, 1, 0, 1]].concat();
        let density = |file: &[u8]| crate::encode::density::read(&[], None, metadata(file).unwrap().irb.as_deref());
        let img = |w, h| DynamicImage::ImageRgb8(image::RgbImage::new(w, h));
        let file = |x, y| with_resources(&crate::meta_write::resource(1005, &[axis(x), axis(y)].concat()));
        for cut in [false, true] {
            let out = encode(&img(30, 20), &file(300, 300), cut).unwrap();
            assert_eq!(density(&out), Density::new(Unit::Inch, (300, 1), (300, 1)), "cut: {cut}");
        }
        // 4 × 4 in `psd`: made 4 × 6 here, to tell the quarter turn.
        let mut tall = file(300, 200);
        tall[14..18].copy_from_slice(&6u32.to_be_bytes());
        assert_eq!(density(&encode(&img(4, 6), &tall, false).unwrap()), Density::new(Unit::Inch, (300, 1), (200, 1)));
        assert_eq!(density(&encode(&img(6, 4), &tall, false).unwrap()), Density::new(Unit::Inch, (200, 1), (300, 1)));
    }

    /// Audit 30/12 N31.d3 (D562): a part of a panorama is not one, also with the proportions of the
    /// whole: its Photo Sphere tags go, those of the whole made smaller stay.
    #[cfg(feature = "magick")]
    #[test]
    fn a_part_of_a_panorama_is_not_one() {
        let xmp = format!(
            r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:GPano="{}" GPano:ProjectionType="equirectangular" xmlns:made="http://made-up.invalid/" made:up="kept"/></rdf:RDF></x:xmpmeta>"#,
            crate::pano::GPANO
        );
        let file = with_resources(&crate::meta_write::resource(1060, xmp.as_bytes()));
        for cut in [false, true] {
            let out = encode(&DynamicImage::ImageRgb8(image::RgbImage::new(40, 20)), &file, cut).unwrap();
            let xmp = String::from_utf8(metadata(&out).unwrap().xmp.expect("no XMP")).unwrap();
            assert!(xmp.contains("made:up=\"kept\""), "{xmp}");
            assert_eq!(xmp.contains("ProjectionType"), !cut, "{xmp}");
        }
    }

    /// Reading again after the audit 0.80.0, R37.2: a panorama saved upside down is not one any more, as in
    /// the other formats (#188): its sky is below. Mirrored it still is.
    #[cfg(feature = "magick")]
    #[test]
    fn a_panorama_upside_down_is_not_one() {
        use crate::transform::{Op, Turn};
        // A made-up address.
        let xmp = format!(
            r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:GPano="{}" GPano:ProjectionType="equirectangular" xmlns:made="http://made-up.invalid/" made:up="kept"/></rdf:RDF></x:xmpmeta>"#,
            crate::pano::GPANO
        );
        let picture = DynamicImage::ImageRgb8(image::RgbImage::new(40, 20));
        let file = encode(&picture, &with_resources(&crate::meta_write::resource(1060, xmp.as_bytes())), false).unwrap();
        for (op, kept) in [(Op::FlipH, true), (Op::FlipV, false), (Op::Half, false)] {
            let (out, _) = crate::save_back::turned_file(&file, "a.psd", Turn::default().then(op)).unwrap();
            let xmp = String::from_utf8(metadata(&out).unwrap().xmp.expect("no XMP")).unwrap();
            assert!(xmp.contains("made:up=\"kept\""), "{op:?}: {xmp}");
            assert_eq!(xmp.contains("ProjectionType"), kept, "{op:?}: {xmp}");
        }
    }

    /// Audit M30.6: the pixels are written in RGB, so a grey or CMYK profile does not go with them;
    /// an RGB one does, and changes no pixel.
    #[cfg(feature = "magick")]
    #[test]
    fn only_an_rgb_profile_is_written_back() {
        let rgb = include_bytes!("../assets/icc/AdobeCompat-v2.icc").to_vec();
        let img = DynamicImage::ImageRgb8(image::RgbImage::from_fn(30, 20, |x, _| image::Rgb([(x * 8) as u8, 100, 200])));
        for space in [b"GRAY", b"CMYK", b"RGB "] {
            let mut icc = rgb.clone();
            icc[16..20].copy_from_slice(space);
            let out = encode(&img, &with_resources(&crate::meta_write::resource(1039, &icc)), false).unwrap();
            assert_eq!(metadata(&out).unwrap().icc, (space == b"RGB ").then_some(icc), "{space:?}");
            assert_eq!(crate::decode::decode_full(&out, "x.psd").unwrap().to_rgb8(), img.to_rgb8());
        }
    }

    /// The resolution info (1005) goes with the Photoshop block of a file converted from the PSD:
    /// 300 dpi stay 300 dpi.
    #[test]
    fn resolution_for_a_copy() {
        use crate::encode::density::{Density, Unit};
        let fixed = [&(300u32 << 16).to_be_bytes()[..], &[0, 1, 0, 1]].concat();
        let resources = crate::meta_write::resource(1005, &[&fixed[..], &fixed].concat());
        let mut file = psd(1, &[], false);
        file.splice(30..34, [&(resources.len() as u32).to_be_bytes()[..], &resources].concat());
        let irb = metadata(&file).unwrap().irb;
        assert_eq!(crate::encode::density::read(&file, None, irb.as_deref()), Density::new(Unit::Inch, (300, 1), (300, 1)));
        assert_eq!(crate::encode::density::read(&psd(1, &[], false), None, metadata(&psd(1, &[], false)).unwrap().irb.as_deref()), None);
    }

    /// A layer section that cannot be walked (cut short) leaves the resources already read: the
    /// copy keeps its XMP and IPTC (#219), and the PSD is not taken as simple.
    #[test]
    fn resources_kept_when_layers_are_broken() {
        let iim = crate::xmp::tests::iim(&[(80, "Ann")]);
        let resources = [crate::meta_write::resource(1060, b"<x:xmpmeta/>"), crate::meta_write::resource(1028, &iim)].concat();
        let mut file = psd(1, &[], false);
        file.splice(30..34, [&(resources.len() as u32).to_be_bytes()[..], &resources].concat());
        // Right after the length of the layer section, and two bytes of its content.
        file.truncate(34 + resources.len() + 4 + 2);
        let m = metadata(&file).expect("the resources read before the layers");
        assert_eq!(m.xmp.as_deref(), Some(&b"<x:xmpmeta/>"[..]));
        assert_eq!(m.irb.as_deref().and_then(crate::meta_write::iim), Some(iim.as_slice()));
        assert!(!simple(&file));
    }

    /// Damaged PSDs (audit 3.18): their metadata, header, layers and the metadata panel give
    /// what they can and never panic.
    #[test]
    fn damaged_psds_never_panic() {
        let iim = crate::xmp::tests::iim(&[(80, "Ann")]);
        let fixed = [&(300u32 << 16).to_be_bytes()[..], &[0, 1, 0, 1]].concat();
        let resources = [
            crate::meta_write::resource(1060, &crate::xmp_fields::tests::LIGHTROOM.as_bytes()[..200]),
            crate::meta_write::resource(1028, &iim),
            crate::meta_write::resource(1039, &[0; 20]),
            crate::meta_write::resource(1005, &[&fixed[..], &fixed].concat()),
        ]
        .concat();
        let mut file = psd(1, &[b"luni", b"lyid"], true);
        file.splice(30..34, [&(resources.len() as u32).to_be_bytes()[..], &resources].concat());
        assert!(metadata(&file).is_some_and(|m| m.irb.is_some() && m.xmp.is_some()));
        crate::meta_write::tests::never_panics(&file, |b| {
            metadata(b);
            header(b);
            layers(b);
            simple(b);
            crate::meta::read_file_with(b, "a.psd", None);
        });
    }

    /// Manual: every PSD in `EYECANSEE_PSD` turned clockwise as "Save" does, written to
    /// `EYECANSEE_PSD_OUT`; prints whether each was flattened.
    #[test]
    #[ignore = "files of your own: EYECANSEE_PSD"]
    fn psd_live() {
        let (src, dst) = (std::env::var("EYECANSEE_PSD").unwrap(), std::env::var("EYECANSEE_PSD_OUT").unwrap());
        for e in std::fs::read_dir(src).unwrap() {
            let path = e.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().to_string();
            let bytes = std::fs::read(&path).unwrap();
            let turn = crate::transform::Turn::default().then(crate::transform::Op::Cw);
            match crate::save_back::turned_file(&bytes, &name, turn) {
                Ok((out, flattened)) => {
                    println!("{name}: ok, flattened {flattened}, {} bytes", out.len());
                    std::fs::write(std::path::Path::new(&dst).join(&name), out).unwrap();
                }
                Err(e) => println!("{name}: ERROR {e}"),
            }
        }
    }
}
