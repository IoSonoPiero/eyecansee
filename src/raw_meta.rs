//! A RAW file converted to another format: its EXIF and the colour profile of the pixels
//! `decode::raw` gives. `kamadak-exif` reads only the RAW files built on TIFF (CR2, NEF, ARW, DNG);
//! rawler reads the camera and shot data of every maker (CR3, RAF, ORF, RW2 too) and fills what
//! is missing. The maker note stays out (`meta::exif_fields`): its offsets point into the RAW file.

use exif::{Field, In, Rational, SRational, Tag, Value};
use rawler::decoders::RawDecodeParams;
use rawler::rawsource::RawSource;

use crate::binary::{u16_at, u32_at};

/// EXIF "ColorSpace" of a camera set to Adobe RGB (DCF "option file"): uncalibrated.
const UNCALIBRATED: u16 = 0xFFFF;

pub struct RawMeta {
    pub exif: Option<Vec<u8>>,
    pub icc: Option<Vec<u8>>,
    pub xmp: Option<Vec<u8>>,
}

/// `None` if rawler does not take the file for a RAW.
#[cfg(test)]
pub fn read(bytes: &[u8]) -> Option<RawMeta> {
    read_placed(bytes, None)
}

/// A position for the EXIF of a copy: latitude and longitude, altitude.
pub type Place = ((f64, f64), Option<f64>);

/// As `read`, with `place` (from the photo's sidecar, #24) in the EXIF instead of the file's own
/// position: it is what the person set in Lightroom or darktable.
pub fn read_placed(bytes: &[u8], place: Option<Place>) -> Option<RawMeta> {
    let src = RawSource::new_from_slice(bytes);
    let decoder = raw_decoder(&src).ok()?;
    let params = RawDecodeParams::default();
    let m = metadata(decoder.as_ref(), &src)?;
    // As `decode::raw`: the camera's own full-size picture when there is one, in the colour space
    // the camera was set to; otherwise developed by rawler, in sRGB. The picture is asked for only
    // when the camera says Adobe RGB (it is decoded once more just to know it is there).
    let adobe = m.exif.color_space == Some(UNCALIBRATED) && matches!(decoder.full_image(&src, &params), Ok(Some(_)));
    let profile: &[u8] = if adobe { include_bytes!("../assets/icc/AdobeCompat-v2.icc") } else { include_bytes!("../assets/icc/sRGB-v2-micro.icc") };
    let (mut fields, little) = merge(exif_fields(bytes), Some((from_rawler(&m), true))).unwrap_or_default();
    if let Some(place) = place {
        placed(&mut fields, place);
    }
    // The sizes of the image written, which JPEG requires: `meta::fit_exif` sets them.
    for tag in [Tag::PixelXDimension, Tag::PixelYDimension] {
        if !fields.iter().any(|f| f.tag == tag) {
            fields.push(field(tag, Value::Long(vec![0])));
        }
    }
    // Fields of every EXIF version are written: the version is the latest (2.32), which has them all.
    fields.retain(|f| f.tag != Tag::ExifVersion);
    fields.push(field(Tag::ExifVersion, Value::Undefined(b"0232".to_vec(), 0)));
    if !fields.iter().any(|f| f.tag == Tag::FlashpixVersion) {
        fields.push(field(Tag::FlashpixVersion, Value::Undefined(b"0100".to_vec(), 0)));
    }
    // Text the standard wants with its character code in front (a Pixel DNG has it as plain ASCII).
    for f in &mut fields {
        if [Tag::GPSProcessingMethod, Tag::GPSAreaInformation, Tag::UserComment].contains(&f.tag)
            && let Value::Ascii(text) = &f.value
        {
            f.value = Value::Undefined([&b"ASCII\0\0\0"[..], &text.concat()].concat(), 0);
        }
    }
    if fields.iter().any(|f| f.tag.context() == exif::Context::Gps) && !fields.iter().any(|f| f.tag == Tag::GPSVersionID) {
        fields.push(field(Tag::GPSVersionID, Value::Byte(vec![2, 3, 0, 0])));
    }
    // The colour space of the pixels written, whatever the file said.
    fields.retain(|f| f.tag != Tag::ColorSpace);
    fields.push(field(Tag::ColorSpace, Value::Short(vec![if adobe { UNCALIBRATED } else { 1 }])));
    Some(RawMeta { exif: crate::meta::write_exif(&fields, little), icc: Some(profile.to_vec()), xmp: xmp(bytes) })
}

/// `fields` with the position `place`: latitude and longitude (degrees, minutes and seconds, as
/// EXIF has them) and, if it has one, altitude, in place of those there were.
fn placed(fields: &mut Vec<Field>, ((lat, lon), alt): Place) {
    let gone = |t: Tag| [Tag::GPSLatitude, Tag::GPSLatitudeRef, Tag::GPSLongitude, Tag::GPSLongitudeRef].contains(&t) || (alt.is_some() && [Tag::GPSAltitude, Tag::GPSAltitudeRef].contains(&t));
    fields.retain(|f| !gone(f.tag));
    let dms = |v: f64| Value::Rational(crate::exif_place::dms(v).map(|(num, denom)| Rational { num, denom }).to_vec());
    let side = |v: f64, plus: &str, minus: &str| Value::Ascii(vec![if v < 0.0 { minus } else { plus }.as_bytes().to_vec()]);
    fields.extend([
        field(Tag::GPSLatitudeRef, side(lat, "N", "S")),
        field(Tag::GPSLatitude, dms(lat)),
        field(Tag::GPSLongitudeRef, side(lon, "E", "W")),
        field(Tag::GPSLongitude, dms(lon)),
    ]);
    if let Some(a) = alt {
        fields.push(field(Tag::GPSAltitudeRef, Value::Byte(vec![(a < 0.0) as u8])));
        fields.push(field(Tag::GPSAltitude, Value::Rational(vec![Rational { num: (a.abs() * 100.0).round() as u32, denom: 100 }])));
    }
}

/// The EXIF of a RAW file as a TIFF block, read as `read` does (the file's own, filled by rawler),
/// without the fields `read` sets for the copy: for the metadata panel, when `kamadak-exif`
/// cannot read the file (CR3, RAF, ORF, RW2, MRW). A JPEG with an EXIF segment kamadak-exif could
/// not read never goes to rawler (`raw_decoder`).
pub fn exif(bytes: &[u8]) -> Option<Vec<u8>> {
    let src = RawSource::new_from_slice(bytes);
    let rawler = raw_decoder(&src).ok().and_then(|d| metadata(d.as_ref(), &src));
    let (fields, little) = merge(exif_fields(bytes), rawler.map(|m| (from_rawler(&m), true)))?;
    crate::meta::write_exif(&fields, little)
}

/// What `raw_decoder` says of a file refused for what it declares, for `decode::raw`.
pub(crate) const COUNTS: &str = "the file declares more than it can hold";

/// rawler's decoder for the file, never for one that begins as a JPEG with an EXIF segment
/// (`FF D8 FF E1`): rawler 0.8.0 reads that as a Minolta "JPEG with EXIF" whatever its name, and
/// its JPEG reader (`Jfif::parse`) goes round for ever on an APP1 segment it cannot read (a JPEG
/// cut in its EXIF, renamed as a RAW, or a RAW damaged at its start: audits 3.18 and RW; fixed in
/// dnglab's main by its PR #839, not yet in a release). Such a file gets the error rawler gives a
/// file it does not know, and so does a Sigma X3F, which rawler 0.8.0 never develops: it reads its
/// EXIF from the wrong byte, and sets aside the GBs those numbers happen to say. One whose
/// directories ask for more memory than its length can need, or go round for ever (`raw_counts`), is
/// damaged (`COUNTS`). Every call that asks rawler for a decoder goes through here.
pub(crate) fn raw_decoder(src: &RawSource) -> rawler::Result<Box<dyn rawler::decoders::Decoder>> {
    let bytes = src.buf();
    let unknown = bytes.starts_with(&[0xFF, 0xD8, 0xFF, 0xE1]) || bytes.starts_with(b"FOVb");
    if !unknown && !crate::raw_counts::sane(bytes) {
        return Err(rawler::RawlerError::DecoderFailed(COUNTS.into()));
    }
    if unknown {
        return Err(rawler::RawlerError::Unsupported { what: "No decoder found".into(), model: String::new(), make: String::new(), mode: String::new() });
    }
    rawler::get_decoder(src)
}

/// rawler's metadata of the file, never for a Sigma X3F: rawler 0.8.0 only reads the directory of
/// an X3F, and its `raw_metadata` there is a `todo!()` that panics (the metadata panel of an X3F
/// showed the panic instead of the fields `kamadak-exif` reads).
pub(crate) fn metadata(decoder: &dyn rawler::decoders::Decoder, src: &RawSource) -> Option<rawler::decoders::RawMetadata> {
    if decoder.format_hint() == rawler::decoders::FormatHint::X3F {
        return None;
    }
    decoder.raw_metadata(src, &RawDecodeParams::default()).ok()
}

/// The XMP packet of a RAW file, wherever the maker put it (a TIFF tag, a CR3 box, the JPEG of a
/// RAF): found by its text, as the XMP specification allows ("packet scanning"). The metadata
/// panel reads that of any image so (`meta::read_file_with`).
pub(crate) fn xmp(bytes: &[u8]) -> Option<Vec<u8>> {
    let find = |from: usize, what: &[u8]| crate::binary::find(bytes.get(from..)?, what).map(|i| from + i);
    // The largest packet: a Hasselblad FFF has an empty one before the real one.
    let mut packets = Vec::new();
    let mut from = 0;
    while let Some(start) = find(from, b"<x:xmpmeta") {
        let Some(end) = find(start, b"</x:xmpmeta>").map(|e| e + b"</x:xmpmeta>".len()) else { break };
        packets.push((start, end));
        from = end;
    }
    let (start, end) = packets.into_iter().max_by_key(|(s, e)| e - s)?;
    // In the standard "<?xpacket" wrapper: the maker's own can end far away, after the padding.
    Some([&b"<?xpacket begin=\"\xEF\xBB\xBF\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>"[..], &bytes[start..end], b"<?xpacket end=\"w\"?>"].concat())
}

/// The EXIF the file itself holds, as `meta::exif_fields`. CR2, NEF, ARW and DNG are TIFF files;
/// ORF and RW2 too, with another number in the header; a RAF has it in its JPEG preview; a CR3 in
/// three TIFF blocks of its own (CMT1 the main directory, CMT2 the EXIF one, CMT4 the GPS one).
fn exif_fields(bytes: &[u8]) -> Option<(Vec<Field>, bool)> {
    let u32_be = |at: usize| Some(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?) as usize);
    match bytes.get(..4)? {
        b"IIRO" | b"IIRS" => return crate::meta::exif_fields(&[b"II*\0", &bytes[4..]].concat()),
        // RW2: the whole EXIF is in the JPEG it holds (tag 0x002E); the main directory fills in.
        b"IIU\0" => {
            let tiff = [b"II*\0", &bytes[4..]].concat();
            let jpeg = exif::Reader::new().read_raw(tiff.clone()).ok().and_then(|e| match e.get_field(Tag(exif::Context::Tiff, 0x2e), In::PRIMARY).map(|f| &f.value) {
                Some(Value::Undefined(jpeg, _)) => crate::meta::exif_fields(jpeg),
                _ => None,
            });
            return merge(jpeg, crate::meta::exif_fields(&tiff));
        }
        b"MMOR" => return crate::meta::exif_fields(&[b"MM\0*", &bytes[4..]].concat()),
        _ => {}
    }
    // MRW: blocks (name, length, data) after an 8-byte header; "TTW" holds a TIFF with the EXIF.
    if bytes.starts_with(b"\0MRM") {
        let mut at = 8;
        while let (Some(name), Some(len)) = (bytes.get(at..at + 4), u32_be(at + 4)) {
            if name == b"\0TTW" {
                return crate::meta::exif_fields(bytes.get(at + 8..(at + 8).checked_add(len)?)?);
            }
            at = at.checked_add(8 + len)?;
        }
        return None;
    }
    if bytes.starts_with(b"FUJIFILMCCD-RAW") {
        let (at, len) = (u32_be(84)?, u32_be(88)?);
        return crate::meta::exif_fields(bytes.get(at..at.checked_add(len)?)?);
    }
    if bytes.get(4..12) == Some(b"ftypcrx ") {
        let mut out = (Vec::new(), true);
        for (name, context) in [(b"CMT1", exif::Context::Tiff), (b"CMT2", exif::Context::Exif), (b"CMT4", exif::Context::Gps)] {
            // A box: its size (4 bytes, big-endian, header included), its name, the TIFF data.
            let Some(at) = bytes.windows(4).take(1 << 20).position(|w| w == name) else { continue };
            let Some(tiff) = at.checked_sub(4).and_then(u32_be).and_then(|size| bytes.get(at + 4..at - 4 + size)) else { continue };
            let Ok(exif) = exif::Reader::new().read_raw(tiff.to_vec()) else { continue };
            out.1 = exif.little_endian();
            // Each block is read as a main directory: its tags belong to the directory it stands for.
            let fields = exif.fields().filter(|f| f.ifd_num == In::PRIMARY).map(|f| Field { tag: Tag(context, f.tag.1), ..f.clone() });
            out.0.extend(fields.filter(crate::meta::keep_field));
        }
        return (!out.0.is_empty()).then_some(out);
    }
    crate::meta::exif_fields(bytes)
}

/// Format, size and colour of a RAW file's picture as `decode::raw` develops it (the camera's
/// crop applied, before the EXIF orientation turns it): from the file's structure only, the
/// sensor data is not read. `None` if rawler cannot read it.
pub fn header(bytes: &[u8]) -> Option<crate::decode::Header> {
    use rawler::decoders::FormatHint;
    let src = RawSource::new_from_slice(bytes);
    let decoder = raw_decoder(&src).ok()?;
    let (format, (size, rgb)) = match decoder.format_hint() {
        // rawler 0.8.0 decompresses a DNG's sensor data even when asked for the "dummy" image
        // (0.4 s for a Leica M10): its tags are read here instead.
        FormatHint::DNG => {
            let ifd = decoder.ifd(rawler::decoders::WellKnownIFD::Raw).ok()??;
            ("DNG".to_string(), dng_shape(&ifd)?)
        }
        hint => {
            tiff_size(decoder.as_ref(), &src, bytes).ok()?;
            let raw = decoder.raw_image(&src, &RawDecodeParams::default(), true).ok()?;
            let name = if hint == FormatHint::Unknown { "RAW".to_string() } else { format!("{hint:?}") };
            (name, developed_shape(&raw))
        }
    };
    // Always at 16 bits per channel (`Intermediate::to_dynamic_image`), also from 12-bit sensors.
    let color = crate::decode::Color { rgb, alpha: false, bits: 16 };
    Some(crate::decode::Header { format, size: size.map(|s| s as u32), color: Some(color) })
}

/// The sizes a RAW file built on TIFF declares in its directories (the sensor's and the
/// previews'), checked against the ceiling (`pixel_limit`) before rawler sets aside the memory
/// of its sensor: its decoders take the size from these tags (Panasonic's and Kodak's own, else
/// ImageWidth and ImageLength) and ask for width × height first, with no ceiling of their own
/// (commented out in rawler 0.8.0), even for the size alone (`dummy`). Audit DS4. A RAF has its
/// own check (`raf_size`), and so have the formats whose size is in their own headers
/// (`raw_size`). DNG's sensor is checked from its own tags (`raw_size::dng`). `src` is `bytes`
/// as rawler reads them.
pub(crate) fn tiff_size(decoder: &dyn rawler::decoders::Decoder, src: &RawSource, bytes: &[u8]) -> Result<(), String> {
    use rawler::decoders::FormatHint::*;
    use rawler::formats::tiff::{GenericTiffReader, reader::TiffReader};
    use rawler::tags::TiffCommonTag::{ImageLength, ImageWidth, KdcLength, KdcWidth, PanaLength, PanaWidth};
    if decoder.format_hint() == RAF {
        return raf_size(src);
    }
    crate::raw_size::check(decoder, src, bytes)?;
    if !matches!(decoder.format_hint(), CR2 | NEF | NRW | ARW | RW2 | DCR | DCS | ERF | KDC | MEF | MOS | ORF | PEF | SRW | TFR) {
        return Ok(());
    }
    // Read as rawler's `get_decoder` read it, which has just succeeded.
    let Ok(tiff) = GenericTiffReader::new_with_buffer(bytes, 0, 0, None) else { return Ok(()) };
    // Kodak's decoder adds 80 columns and 70 rows to the size it declares.
    for (w, h, more) in [(ImageWidth, ImageLength, [0, 0]), (PanaWidth, PanaLength, [0, 0]), (KdcWidth, KdcLength, [80, 70])] {
        for ifd in tiff.find_ifds_with_tag(w) {
            let get = |tag, more: u64| ifd.get_entry(tag).and_then(|e| e.value.get_usize(0).ok().flatten()).map_or(0, |v| v as u64 + more);
            crate::pixel_limit::check(get(w, more[0]), get(h, more[1]))?;
        }
    }
    Ok(())
}

/// The sizes a Fujifilm RAF declares, checked before rawler sets aside the memory of its sensor.
/// A RAF can say them in more than one place, and rawler uses one: the tags 0xF001 and 0xF002 of
/// the directory that says where the sensor data is (0xF007), else the RAF block. Only that one is
/// looked at (`raf_sensors`): another that disagrees refuses nothing. The three parts are read as
/// rawler's `parse_raf` reads them; one that cannot be read is not there for rawler either.
fn raf_size(src: &RawSource) -> Result<(), String> {
    use rawler::decoders::raf::{FujiIFD, RafTags, parse_raf_format};
    use rawler::formats::tiff::{Entry, IFD};
    use rawler::tags::TiffCommonTag::{Make, Model};
    // The parts of a RAF: the header keeps where each starts, as a big-endian u32.
    let start = |at| src.subview(at, 4).ok().map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]));
    let main = start(84).and_then(|o| IFD::new_root(&mut src.reader(), o.wrapping_add(12)).ok());
    let fuji = start(100).and_then(|o| IFD::new_root_with_correction(&mut src.reader(), 0, o, 0, 10, &[FujiIFD::FujiIFD.into()]).ok());
    let block = start(92).and_then(|o| parse_raf_format(src, o).ok());
    // A value missing or of another type is 0, as for rawler.
    let number = |e: &Entry, i| e.value.get_usize(i).ok().flatten().unwrap_or(0) as u64;
    // The RAF block says the height first.
    let in_block = |tag: RafTags| block.as_ref()?.get_entry(tag).map(|e| (number(e, 1), number(e, 0)));
    let full = in_block(RafTags::RawImageFullSize);
    let size = |ifd: &IFD| match ifd.get_entry(FujiIFD::RawImageFullWidth) {
        Some(w) => ifd.get_entry(FujiIFD::RawImageFullHeight).map(|h| (number(w, 0), number(h, 0))),
        None => full,
    };
    let sizes: Vec<_> = match &main {
        Some(main) if main.has_entry(FujiIFD::StripOffsets) => size(main).into_iter().collect(),
        // Without the Fujifilm TIFF rawler makes one up, that has no size.
        _ if fuji.is_none() => full.into_iter().chain(main.iter().flat_map(raf_sensors).filter_map(size)).collect(),
        _ => [&main, &fuji].into_iter().flatten().flat_map(raf_sensors).filter_map(size).collect(),
    };
    let text = |tag| main.as_ref()?.get_entry(tag)?.value.get_string().ok().map(|s| s.trim_end());
    let rotated = matches!((text(Make), text(Model)), (Some(make), Some(model)) if raf_rotated(make, model));
    // rawler uses the crop only when the block says where it starts too.
    let crop = in_block(RafTags::RawImageCropTopLeft).and(in_block(RafTags::RawImageCroppedSize));
    raf_sizes(&sizes, crop, rotated)
}

/// The directories rawler can take as the one of the sensor data in `ifd`: itself, else those
/// below it. Which of these comes first can change from a run to the next (a `HashMap`): all of
/// them (in the files of the cameras there is one).
fn raf_sensors(ifd: &rawler::formats::tiff::IFD) -> Vec<&rawler::formats::tiff::IFD> {
    if ifd.has_entry(rawler::decoders::raf::FujiIFD::StripOffsets) {
        return vec![ifd];
    }
    ifd.sub_ifds().values().flatten().flat_map(raf_sensors).collect()
}

/// The error of a RAF whose crop is larger than its sensor.
pub(crate) const RAF_CROP: &str = "RAF: the crop is larger than the sensor";

/// The camera's own picture in a RAW file, upright: for a RAF refused for its crop (`RAF_CROP`)
/// that ImageMagick did not develop either.
pub(crate) fn preview(bytes: &[u8]) -> Option<image::DynamicImage> {
    let src = RawSource::new_from_slice(bytes);
    let decoder = raw_decoder(&src).ok()?;
    let mut img = decoder.preview_image(&src, &RawDecodeParams::default()).ok()??;
    if let Some(o) = orientation_of(decoder.as_ref(), &src, bytes) {
        img.apply_orientation(o);
    }
    Some(img)
}

/// A Fujifilm camera whose sensor rawler turns by 45 degrees (SuperCCD), into a larger square.
fn raf_rotated(make: &str, model: &str) -> bool {
    let camera = rawler::global_loader().get_cameras().get(&(make.to_string(), model.to_string(), String::new()));
    camera.is_some_and(|c| c.find_hint("fuji_rotation") || c.find_hint("fuji_rotation_alt"))
}

/// The rule of `raf_size`: no size declared for the sensor over the ceiling, nor the square a
/// `rotated` sensor is turned into (the camera's borders only make it smaller), nor the crop,
/// which must also fit in the sensor (rawler sets aside its memory before it looks). A `rotated`
/// sensor does not use the file's crop.
fn raf_sizes(sizes: &[(u64, u64)], crop: Option<(u64, u64)>, rotated: bool) -> Result<(), String> {
    for &(w, h) in sizes {
        crate::pixel_limit::check(w, h)?;
        if rotated {
            let side = w.saturating_add(h / 2).max(h.saturating_add(w / 2));
            crate::pixel_limit::check(side, side)?;
        }
    }
    let Some((cw, ch)) = crop.filter(|_| !rotated) else { return Ok(()) };
    crate::pixel_limit::check(cw, ch)?;
    if sizes.iter().any(|&(w, h)| cw > w || ch > h) {
        return Err(RAF_CROP.to_string());
    }
    Ok(())
}

/// The pixels of a DNG's sensor from its tags, nothing decompressed (`thumb_memory`). `None` for
/// the other RAW formats: rawler gives their size only with the sensor data (`dummy` or not, it
/// sets aside the memory of the declared size first).
/// `bytes` may be only the start of the file (`view_memory::HEAD`): a DNG is a TIFF, so nothing
/// else is given to rawler, whose parsers index the bytes without checking them. A CRW cut short
/// made it panic (its directory is read from the last bytes, here the middle of the file: index
/// 2870992761 in 262144 bytes, 21/11/2026), which ended the loader's task. A TIFF that still
/// makes it panic is not a DNG for this.
pub fn dng_pixels(bytes: &[u8]) -> Option<u64> {
    if !(bytes.starts_with(b"II*\0") || bytes.starts_with(b"MM\0*")) {
        return None;
    }
    std::panic::catch_unwind(|| tiff_dng_pixels(bytes)).ok().flatten()
}

/// `dng_pixels` of a TIFF.
fn tiff_dng_pixels(bytes: &[u8]) -> Option<u64> {
    use rawler::tags::TiffCommonTag;
    let src = RawSource::new_from_slice(bytes);
    let decoder = raw_decoder(&src).ok()?;
    if decoder.format_hint() != rawler::decoders::FormatHint::DNG {
        return None;
    }
    let ifd = decoder.ifd(rawler::decoders::WellKnownIFD::Raw).ok()??;
    let get = |tag| ifd.get_entry(tag).map(|e| e.force_usize(0) as u64);
    Some(get(TiffCommonTag::ImageWidth)?.saturating_mul(get(TiffCommonTag::ImageLength)?))
}

/// Size and colour (`true`) of the picture `RawDevelop::develop_intermediate` makes with its
/// default steps: the default crop, else the active area, else the whole sensor, which old
/// Fujifilm sensors turn by 45°. A colour filter or several components per pixel give colour.
fn developed_shape(raw: &rawler::RawImage) -> ([usize; 2], bool) {
    let size = match (raw.crop_area.or(raw.active_area), raw.fuji_rotation_width) {
        (Some(crop), _) => [crop.d.w, crop.d.h],
        (None, Some(t)) => {
            let s = if raw.camera.find_hint("fuji_rotate_90cw") { raw.height } else { raw.width } as f64;
            let (a, b) = ((t as f64 * std::f64::consts::SQRT_2) as usize, ((s - t as f64) * std::f64::consts::SQRT_2) as usize);
            [a.max(b), a.min(b)]
        }
        (None, None) => [raw.width, raw.height],
    };
    (size, raw.cpp > 1 || matches!(raw.photometric, rawler::rawimage::RawPhotometricInterpretation::Cfa(_)))
}

/// `developed_shape` from the tags of a DNG's raw image, as rawler's DNG decoder reads them:
/// DefaultCropSize, else ActiveArea (top, left, bottom, right), else the whole image.
fn dng_shape(ifd: &rawler::formats::tiff::IFD) -> Option<([usize; 2], bool)> {
    use rawler::tags::{DngTag, TiffCommonTag};
    let get = |e: Option<&rawler::formats::tiff::Entry>, i| e.map(|e| e.force_usize(i));
    let crop = ifd.get_entry(DngTag::DefaultCropOrigin).and(ifd.get_entry(DngTag::DefaultCropSize));
    let area = ifd.get_entry(DngTag::ActiveArea);
    let size = match (crop, area) {
        (Some(c), _) => [get(Some(c), 0)?, get(Some(c), 1)?],
        (None, Some(a)) => [a.force_usize(3).checked_sub(a.force_usize(1))?, a.force_usize(2).checked_sub(a.force_usize(0))?],
        (None, None) => [get(ifd.get_entry(TiffCommonTag::ImageWidth), 0)?, get(ifd.get_entry(TiffCommonTag::ImageLength), 0)?],
    };
    let cpp = get(ifd.get_entry(TiffCommonTag::SamplesPerPixel), 0).unwrap_or(1);
    let cfa = get(ifd.get_entry(TiffCommonTag::PhotometricInt), 0) == Some(32803);
    Some((size, cpp > 1 || cfa))
}

/// The orientation `decode::raw` turns a developed RAW photo by: rawler's, else the file's own.
pub(crate) fn orientation_of(decoder: &dyn rawler::decoders::Decoder, src: &RawSource, bytes: &[u8]) -> Option<image::metadata::Orientation> {
    let exif = metadata(decoder, src).and_then(|m| m.exif.orientation).or_else(|| orientation(bytes));
    exif.and_then(|o| image::metadata::Orientation::from_exif(o as u8))
}

/// `orientation_of` the file `bytes`, for its size as it is shown (`decode::header_shown`).
pub(crate) fn shown_orientation(bytes: &[u8]) -> Option<image::metadata::Orientation> {
    let src = RawSource::new_from_slice(bytes);
    orientation_of(raw_decoder(&src).ok()?.as_ref(), &src, bytes)
}

/// The EXIF orientation of a RAW file as the file holds it, for `decode::raw` when rawler gives
/// none.
pub fn orientation(bytes: &[u8]) -> Option<u16> {
    let exif = exif_fields(bytes).and_then(|(fields, _)| fields.iter().find(|f| f.tag == Tag::Orientation)?.value.get_uint(0).and_then(|o| u16::try_from(o).ok()));
    exif.or_else(|| ciff_orientation(bytes))
}

/// Records read at most in a CIFF file: its sub-heaps could point at each other.
const CIFF_RECORDS: usize = 4096;

/// The rotation of a Canon CRW (CIFF) file as an EXIF orientation (#8): old Canon cameras (EOS
/// 300D, D30, D60, 10D…) write it only in their own records, which rawler does not read.
/// ImageInfo, record 0x1810 (in the ImageProps sub-heap 0x300a), is 32-bit: width, height,
/// pixel aspect ratio, then Rotation as int32s (ExifTool, https://exiftool.org/TagNames/CanonRaw.html
/// and https://exiftool.org/canon_raw.html for the heaps), in degrees: dcraw 1.478 (`parse_ciff`
/// and the `(flip+3600) % 360` switch) makes 90 its flip 6, 180 flip 3, 270 flip 5, which its
/// Orientation table ("50132467") gives for EXIF 6, 3 and 8. A file not trusted: every offset
/// checked, sub-heaps 8 deep and `CIFF_RECORDS` records at most.
pub fn ciff_orientation(b: &[u8]) -> Option<u16> {
    let little = match b.get(..2)? {
        b"II" => true,
        b"MM" => false,
        _ => return None,
    };
    if b.get(6..14)? != b"HEAPCCDR" {
        return None;
    }
    let root = u32_at(b, 2, little)? as usize;
    let mut budget = CIFF_RECORDS;
    let rotation = ciff_rotation(b.get(root..)?, little, 0, &mut budget)?;
    match rotation.rem_euclid(360) {
        90 => Some(6),
        180 => Some(3),
        270 => Some(8),
        _ => None,
    }
}

/// Rotation in the heap `heap` or in one of its sub-heaps: the last 4 bytes give where its table
/// starts, a count of records of 10 bytes (type, size, offset in the heap). Bits 14-15 of the
/// type say where the data is (0: in the heap), bits 11-13 its format (0x2800 and 0x3000: a
/// sub-heap), the rest which record it is.
fn ciff_rotation(heap: &[u8], little: bool, depth: u32, budget: &mut usize) -> Option<i32> {
    let table = u32_at(heap, heap.len().checked_sub(4)?, little)? as usize;
    let count = u16_at(heap, table, little)? as usize;
    for i in 0..count {
        *budget = budget.checked_sub(1)?;
        let at = table.checked_add(2 + 10 * i)?;
        let (kind, size, offset) = (u16_at(heap, at, little)?, u32_at(heap, at + 2, little)? as usize, u32_at(heap, at + 6, little)? as usize);
        if kind & 0xC000 != 0 {
            continue;
        }
        let Some(data) = offset.checked_add(size).and_then(|end| heap.get(offset..end)) else { continue };
        let found = match kind & 0x3800 {
            0x2800 | 0x3000 if depth < 8 => ciff_rotation(data, little, depth + 1, budget),
            _ if kind == 0x1810 && data.len() >= 16 => u32_at(data, 12, little).map(|r| r as i32),
            _ => None,
        };
        if found.is_some() {
            return found;
        }
    }
    None
}

/// The fields of `a`, then those of `b` that `a` does not have.
fn merge(a: Option<(Vec<Field>, bool)>, b: Option<(Vec<Field>, bool)>) -> Option<(Vec<Field>, bool)> {
    let Some((mut fields, little)) = a else { return b };
    for f in b.map(|b| b.0).unwrap_or_default() {
        if !fields.iter().any(|g| g.tag == f.tag && g.ifd_num == f.ifd_num) {
            fields.push(f);
        }
    }
    Some((fields, little))
}

fn field(tag: Tag, value: Value) -> Field {
    Field { tag, ifd_num: In::PRIMARY, value }
}

/// The EXIF fields rawler read, as `kamadak-exif` fields. The orientation stays out: the pixels
/// are turned upright.
fn from_rawler(m: &rawler::decoders::RawMetadata) -> Vec<Field> {
    let e = &m.exif;
    let ascii = |s: &str| Value::Ascii(vec![s.as_bytes().to_vec()]);
    let r = |v: &rawler::formats::tiff::Rational| Rational { num: v.n, denom: v.d };
    let sr = |v: &rawler::formats::tiff::SRational| SRational { num: v.n, denom: v.d };
    let mut out = Vec::new();
    let mut put = |tag, value: Option<Value>| {
        if let Some(value) = value {
            out.push(field(tag, value));
        }
    };
    let text = |s: &Option<String>| s.as_deref().filter(|s| !s.is_empty()).map(ascii);
    let short = |v: Option<u16>| v.map(|v| Value::Short(vec![v]));
    let long = |v: Option<u32>| v.map(|v| Value::Long(vec![v]));
    let rat = |v: &Option<rawler::formats::tiff::Rational>| v.as_ref().map(|v| Value::Rational(vec![r(v)]));
    let srat = |v: &Option<rawler::formats::tiff::SRational>| v.as_ref().map(|v| Value::SRational(vec![sr(v)]));
    put(Tag::Make, (!m.make.is_empty()).then(|| ascii(&m.make)));
    put(Tag::Model, (!m.model.is_empty()).then(|| ascii(&m.model)));
    put(Tag::Artist, text(&e.artist));
    put(Tag::Copyright, text(&e.copyright));
    put(Tag::DateTime, text(&e.modify_date));
    put(Tag::ExposureTime, rat(&e.exposure_time));
    put(Tag::FNumber, rat(&e.fnumber));
    put(Tag::ApertureValue, rat(&e.aperture_value));
    put(Tag::BrightnessValue, srat(&e.brightness_value));
    put(Tag::PhotographicSensitivity, short(e.iso_speed_ratings));
    put(Tag::ISOSpeed, long(e.iso_speed));
    put(Tag::RecommendedExposureIndex, long(e.recommended_exposure_index));
    put(Tag::SensitivityType, short(e.sensitivity_type));
    put(Tag::ExposureBiasValue, srat(&e.exposure_bias));
    put(Tag::DateTimeOriginal, text(&e.date_time_original));
    put(Tag::DateTimeDigitized, text(&e.create_date));
    put(Tag::ExposureProgram, short(e.exposure_program));
    put(Tag::OffsetTime, text(&e.offset_time));
    put(Tag::OffsetTimeOriginal, text(&e.offset_time_original));
    put(Tag::OffsetTimeDigitized, text(&e.offset_time_digitized));
    put(Tag::SubSecTime, text(&e.sub_sec_time));
    put(Tag::SubSecTimeOriginal, text(&e.sub_sec_time_original));
    put(Tag::SubSecTimeDigitized, text(&e.sub_sec_time_digitized));
    put(Tag::ShutterSpeedValue, srat(&e.shutter_speed_value));
    put(Tag::MaxApertureValue, rat(&e.max_aperture_value));
    put(Tag::SubjectDistance, rat(&e.subject_distance));
    put(Tag::MeteringMode, short(e.metering_mode));
    put(Tag::LightSource, short(e.light_source));
    put(Tag::Flash, short(e.flash));
    put(Tag::FocalLength, rat(&e.focal_length));
    put(Tag::FlashEnergy, rat(&e.flash_energy));
    put(Tag::ExposureMode, short(e.exposure_mode));
    put(Tag::WhiteBalance, short(e.white_balance));
    put(Tag::SceneCaptureType, short(e.scene_capture_type));
    put(Tag::SubjectDistanceRange, short(e.subject_distance_range));
    put(Tag::CameraOwnerName, text(&e.owner_name));
    put(Tag::BodySerialNumber, text(&e.serial_number));
    put(Tag::LensSerialNumber, text(&e.lens_serial_number));
    put(Tag::LensMake, text(&e.lens_make));
    put(Tag::LensModel, text(&e.lens_model));
    put(Tag::LensSpecification, e.lens_spec.as_ref().map(|s| Value::Rational(s.iter().map(r).collect())));
    put(Tag::UserComment, e.user_comment.as_deref().filter(|s| !s.trim().is_empty()).map(|s| Value::Undefined([b"ASCII\0\0\0", s.as_bytes()].concat(), 0)));
    if let Some(g) = &e.gps {
        out.extend(gps(g));
    }
    out
}

/// The GPS fields rawler read.
fn gps(g: &rawler::exif::ExifGPS) -> Vec<Field> {
    let r = |v: &rawler::formats::tiff::Rational| Rational { num: v.n, denom: v.d };
    let mut out = Vec::new();
    let mut put = |tag, value: Option<Value>| {
        if let Some(value) = value {
            out.push(field(tag, value));
        }
    };
    let text = |s: &Option<String>| s.as_deref().filter(|s| !s.is_empty()).map(|s| Value::Ascii(vec![s.as_bytes().to_vec()]));
    let rat = |v: &Option<rawler::formats::tiff::Rational>| v.as_ref().map(|v| Value::Rational(vec![r(v)]));
    let three = |v: &Option<[rawler::formats::tiff::Rational; 3]>| v.as_ref().map(|v| Value::Rational(v.iter().map(r).collect()));
    put(Tag::GPSVersionID, g.gps_version_id.map(|v| Value::Byte(v.to_vec())));
    put(Tag::GPSLatitudeRef, text(&g.gps_latitude_ref));
    put(Tag::GPSLatitude, three(&g.gps_latitude));
    put(Tag::GPSLongitudeRef, text(&g.gps_longitude_ref));
    put(Tag::GPSLongitude, three(&g.gps_longitude));
    put(Tag::GPSAltitudeRef, g.gps_altitude_ref.map(|v| Value::Byte(vec![v])));
    put(Tag::GPSAltitude, rat(&g.gps_altitude));
    put(Tag::GPSTimeStamp, three(&g.gps_timestamp));
    put(Tag::GPSSatellites, text(&g.gps_satellites));
    put(Tag::GPSStatus, text(&g.gps_status));
    put(Tag::GPSMeasureMode, text(&g.gps_measure_mode));
    put(Tag::GPSDOP, rat(&g.gps_dop));
    put(Tag::GPSSpeedRef, text(&g.gps_speed_ref));
    put(Tag::GPSSpeed, rat(&g.gps_speed));
    put(Tag::GPSTrackRef, text(&g.gps_track_ref));
    put(Tag::GPSTrack, rat(&g.gps_track));
    put(Tag::GPSImgDirectionRef, text(&g.gps_img_direction_ref));
    put(Tag::GPSImgDirection, rat(&g.gps_img_direction));
    put(Tag::GPSMapDatum, text(&g.gps_map_datum));
    put(Tag::GPSDateStamp, text(&g.gps_date_stamp));
    out
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A TIFF block with `fields`, little-endian.
    fn tiff(fields: &[Field]) -> Vec<u8> {
        crate::meta::write_exif(fields, true).unwrap()
    }

    fn ascii(s: &str) -> Value {
        Value::Ascii(vec![s.as_bytes().to_vec()])
    }

    #[test]
    fn exif_of_orf_and_cr3() {
        let make = field(Tag::Make, ascii("OM"));
        let shot = field(Tag::DateTimeOriginal, ascii("2026:11:04 10:00:00"));
        // ORF: a TIFF with "IIRO", or "IIRS", in place of "II*\0".
        for start in [b"IIRO", b"IIRS"] {
            let mut orf = tiff(&[make.clone(), shot.clone()]);
            orf[..4].copy_from_slice(start);
            let (fields, _) = exif_fields(&orf).unwrap_or_default();
            assert!(fields.iter().any(|f| f.tag == Tag::Make) && fields.iter().any(|f| f.tag == Tag::DateTimeOriginal), "{start:?}");
        }
        // CR3: the EXIF directory as the main one of the CMT2 box, the GPS one in CMT4.
        let boxed = |name: &[u8; 4], data: Vec<u8>| [&(data.len() as u32 + 8).to_be_bytes()[..], name, &data].concat();
        let as_main = |tag: Tag, value| tiff(&[field(Tag(exif::Context::Tiff, tag.1), value)]);
        let cr3 = [
            &[0, 0, 0, 24][..],
            b"ftypcrx \0\0\0\x01crx isom",
            &boxed(b"CMT1", tiff(&[make])),
            &boxed(b"CMT2", as_main(Tag::DateTimeOriginal, ascii("2026:11:04 10:00:00"))),
            &boxed(b"CMT4", as_main(Tag::GPSLatitudeRef, ascii("N"))),
        ]
        .concat();
        let (fields, _) = exif_fields(&cr3).unwrap();
        for tag in [Tag::Make, Tag::DateTimeOriginal, Tag::GPSLatitudeRef] {
            assert!(fields.iter().any(|f| f.tag == tag), "{tag}");
        }
    }

    #[test]
    fn exif_of_mrw() {
        let ttw = tiff(&[field(Tag::Make, ascii("Minolta")), field(Tag::Orientation, Value::Short(vec![6]))]);
        let block = |name: &[u8; 4], data: &[u8]| [&name[..], &(data.len() as u32).to_be_bytes(), data].concat();
        let blocks = [block(b"\0PRD", &[0; 24]), block(b"\0TTW", &ttw)].concat();
        let mrw = [&b"\0MRM"[..], &(blocks.len() as u32).to_be_bytes(), &blocks].concat();
        let (fields, _) = exif_fields(&mrw).unwrap();
        assert!(fields.iter().any(|f| f.tag == Tag::Make));
        assert_eq!(orientation(&mrw), Some(6));
    }

    /// A CIFF heap: `data` then the table of `records` (type, size, offset), its offset last.
    pub(crate) fn heap(data: &[u8], records: &[(u16, u32, u32)]) -> Vec<u8> {
        let mut h = data.to_vec();
        h.extend_from_slice(&(records.len() as u16).to_le_bytes());
        for &(kind, size, offset) in records {
            h.extend_from_slice(&[kind.to_le_bytes().as_slice(), &size.to_le_bytes(), &offset.to_le_bytes()].concat());
        }
        h.extend_from_slice(&(data.len() as u32).to_le_bytes());
        h
    }

    /// A CRW as the EOS 300D writes it: ImageInfo (0x1810) with `rotation` in the ImageProps
    /// sub-heap (0x300a), after a record whose data is in the record itself.
    fn crw(rotation: i32) -> Vec<u8> {
        let info: Vec<u8> = [3072u32, 2048, 1.0f32.to_bits(), rotation as u32, 8, 24, 257].iter().flat_map(|v| v.to_le_bytes()).collect();
        let props = heap(&info, &[(0x5803, 0x20001, 0x4120_0000), (0x1810, 28, 0)]);
        ciff(&heap(&props, &[(0x300a, props.len() as u32, 0)]))
    }

    /// A CIFF file of 26 bytes of header (order, its length, signature, version, 8 reserved)
    /// and the root heap.
    pub(crate) fn ciff(root: &[u8]) -> Vec<u8> {
        [&b"II"[..], &26u32.to_le_bytes(), b"HEAPCCDR", &[2, 0, 1, 0], &[0; 8], root].concat()
    }

    /// The rotation of a CRW (#8) in degrees, as dcraw reads it: 90 → EXIF 6, 180 → 3, 270 (or
    /// -90) → 8, none for 0.
    #[test]
    fn crw_rotation() {
        for (degrees, exif) in [(0, None), (90, Some(6)), (180, Some(3)), (270, Some(8)), (-90, Some(8))] {
            assert_eq!(orientation(&crw(degrees)), exif, "{degrees}");
        }
    }

    /// A CRW not to be trusted: cut anywhere, no panic and no other rotation (cut right after
    /// ImageProps, that is a whole heap of its own); with a heap holding itself, it stops at once.
    #[test]
    fn crw_damaged() {
        let file = crw(90);
        for end in 0..file.len() {
            assert!(matches!(ciff_orientation(&file[..end]), None | Some(6)), "cut at {end}");
        }
        // 50 records, each a sub-heap that is the heap itself: 50^8 without a limit.
        let looped = heap(&[], &[(0x300a, 2 + 10 * 50 + 4, 0); 50]);
        // On a thread, with a wide limit (audit P.3: 1 s was tight on a busy machine); without
        // the limit it would never end.
        let (tx, rx) = std::sync::mpsc::channel();
        let file = ciff(&looped);
        std::thread::spawn(move || tx.send(ciff_orientation(&file)));
        assert_eq!(rx.recv_timeout(crate::test_wait::limit(crate::test_wait::SECS)), Ok(None), "the heap holding itself still read");
        // Offsets past the end, a table past the end.
        let mut far = crw(90);
        let n = far.len();
        far[n - 4..].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(ciff_orientation(&far), None);
    }

    /// A JPEG cut inside its EXIF segment (a download that stopped): rawler 0.8.0's JPEG reader
    /// (`Jfif::parse`) reads the same marker again for ever after an APP1 it cannot read, and the
    /// metadata panel, which asks rawler when kamadak-exif cannot read the EXIF, never ended: a
    /// core at 100 % until the app was closed (audit 3.18).
    #[test]
    fn a_cut_jpeg_never_holds_the_panel() {
        for cut in [&[0xFF, 0xD8, 0xFF, 0xE1][..], &[0xFF, 0xD8, 0xFF, 0xE1, 0, 0x40, b'E', b'x', b'i', b'f', 0, 0]] {
            let (done, ended) = std::sync::mpsc::channel();
            let file = cut.to_vec();
            std::thread::spawn(move || done.send(exif(&file)));
            assert_eq!(ended.recv_timeout(crate::test_wait::limit(crate::test_wait::SECS)), Ok(None), "{cut:?}");
        }
    }

    /// The same cut JPEG named as a RAW (a JPEG renamed, a RAW damaged at its start): rawler 0.8.0
    /// takes a file that begins with `FF D8 FF E1` for a Minolta "JPEG with EXIF" whatever its
    /// name, and every way that asks it for a decoder went round for ever as the panel did:
    /// the viewer, the header of the panel, the EXIF of a copy (audit RW).
    #[test]
    fn a_cut_jpeg_named_as_a_raw_never_holds_a_thread() {
        type Read = fn(&[u8]) -> bool;
        let ways: [(&str, Read); 3] = [
            ("decode_full", |b| crate::decode::decode_full(b, "x.dng").is_err()),
            ("header", |b| crate::decode::header(b, "x.arw").is_none()),
            ("read_placed", |b| read_placed(b, None).is_none()),
        ];
        // All started at once, so that each one held says so in 10 s.
        let mut calls = Vec::new();
        for cut in [&[0xFF, 0xD8, 0xFF, 0xE1][..], &[0xFF, 0xD8, 0xFF, 0xE1, 0, 0x40, b'E', b'x', b'i', b'f', 0, 0]] {
            for (way, read) in ways {
                let (done, ended) = std::sync::mpsc::channel();
                let file = cut.to_vec();
                std::thread::spawn(move || done.send(read(&file)));
                calls.push((format!("{way} {cut:?}"), ended));
            }
        }
        let until = std::time::Instant::now() + crate::test_wait::limit(crate::test_wait::SECS);
        let held: Vec<_> = calls.into_iter().filter(|(_, ended)| ended.recv_timeout(until.saturating_duration_since(std::time::Instant::now())) != Ok(true)).map(|(call, _)| call).collect();
        assert!(held.is_empty(), "not ended in time, or read: {held:?}");
    }

    /// A file `raw_decoder` turns away gets the very error rawler gives a file it does not know:
    /// nothing new to read where it is shown (audit RW).
    #[test]
    fn a_jpeg_turned_away_has_the_error_of_an_unknown_file() {
        let unknown = rawler::get_decoder(&RawSource::new_from_slice(b"nothing a camera wrote")).err().map(|e| e.to_string());
        let turned = raw_decoder(&RawSource::new_from_slice(&[0xFF, 0xD8, 0xFF, 0xE1])).err().map(|e| e.to_string());
        assert!(unknown.is_some());
        assert_eq!(turned, unknown);
    }

    // `notes/test-files` is the developer's private collection: the tests that read it are left out on
    // purpose (`#[ignore]`). The public zips of the `test-files` release hold other files.
    /// The real EOS 300D CRW of the test files (`notes/test-files/online/raw`, Rotation 270 in
    /// ImageInfo, no EXIF) comes out upright, in portrait; the same file with the rotation set to
    /// 90 (a copy, here only) is turned the other way, at 0 it stays in landscape (#8). Written
    /// to `EYECANSEE_SAMPLES_OUT`, if set, to look at.
    #[test]
    #[ignore = "a RAW of the private collection"]
    fn crw_portrait_live() {
        use image::GenericImageView;
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("notes/test-files/online/raw/Canon-EOS300D-rot-adobergb.crw");
        let bytes = std::fs::read(&path).expect("test-files/scarica.sh online-raw");
        assert_eq!(orientation(&bytes), Some(8));
        // ImageInfo (3072, 2048, 1.0, 270), its rotation replaced in a copy.
        let info = [0, 12, 0, 0, 0, 8, 0, 0, 0, 0, 0x80, 0x3F, 14, 1, 0, 0];
        let at = bytes.windows(16).position(|w| w == info).expect("ImageInfo") + 12;
        let with = |r: i32| {
            let mut b = bytes.clone();
            b[at..at + 4].copy_from_slice(&r.to_le_bytes());
            b
        };
        let out = std::env::var_os("EYECANSEE_SAMPLES_OUT");
        let mut seen = Vec::new();
        for (r, portrait) in [(270, true), (90, true), (0, false)] {
            let b = with(r);
            let img = crate::decode::decode_full(&b, "a.crw").unwrap();
            assert_eq!(img.width() < img.height(), portrait, "rotation {r}: {:?}", img.dimensions());
            let thumb = crate::decode::thumbnail(&b, "a.crw", 256).unwrap();
            assert_eq!(thumb.width() < thumb.height(), portrait, "thumbnail, rotation {r}");
            if let Some(dir) = &out {
                thumb.save(std::path::Path::new(dir).join(format!("crw-{r}.png"))).unwrap();
            }
            seen.push(img);
        }
        // 270 and 90: the same picture turned by half a turn.
        let mut half = seen[1].clone();
        crate::transform::Turn::default().then(crate::transform::Op::Cw).then(crate::transform::Op::Cw).apply(&mut half);
        assert_eq!(half.to_rgb8().get_pixel(100, 100), seen[0].to_rgb8().get_pixel(100, 100));
    }

    /// The smallest file rawler takes for a Sigma X3F: the "FOVb" mark and an empty directory.
    /// Its metadata was a `todo!()` in rawler 0.8.0 that panicked (#7).
    #[test]
    fn x3f_metadata() {
        let x3f = [&b"FOVb\0\0\0\0SECd"[..], &0x0002_0000u32.to_le_bytes(), &0u32.to_le_bytes(), &8u32.to_le_bytes()].concat();
        assert!(rawler::get_decoder(&RawSource::new_from_slice(&x3f)).is_ok());
        assert!(raw_decoder(&RawSource::new_from_slice(&x3f)).is_err());
        assert!(exif(&x3f).is_none());
        assert!(read(&x3f).is_none());
        assert!(crate::meta::read_file(&x3f, "a.x3f").is_none());
    }

    #[test]
    fn merge_keeps_the_first() {
        let a = Some((vec![field(Tag::Model, ascii("A"))], true));
        let b = Some((vec![field(Tag::Model, ascii("B")), field(Tag::Make, ascii("M"))], false));
        let (fields, little) = merge(a, b).unwrap();
        assert!(little);
        assert_eq!(fields.len(), 2);
        assert_eq!(fields[0].display_value().to_string(), "\"A\"");
        assert!(merge(None, None).is_none());
    }

    #[test]
    fn xmp_found_and_wrapped() {
        let file = b"junk<?xpacket begin=''?><x:xmpmeta xmlns:x='adobe:ns:meta/'><rdf/></x:xmpmeta>   pad <?xpacket end='w'?>junk";
        let xmp = xmp(file).unwrap();
        assert!(xmp.starts_with(b"<?xpacket begin=") && xmp.ends_with(b"<?xpacket end=\"w\"?>"));
        assert!(xmp.windows(10).any(|w| w == b"<x:xmpmeta") && !xmp.windows(4).any(|w| w == b"junk"));
        assert_eq!(super::xmp(b"no packet here"), None);
        // The largest of two packets.
        let two = b"<x:xmpmeta/></x:xmpmeta> <x:xmpmeta><rdf>real</rdf></x:xmpmeta>";
        assert!(super::xmp(two).unwrap().windows(4).any(|w| w == b"real"));
        // A packet never closed ends the search: the one before it is taken, alone none.
        let open = b"<x:xmpmeta>first</x:xmpmeta><x:xmpmeta> a much longer packet, never closed";
        assert!(super::xmp(open).unwrap().windows(5).any(|w| w == b"first"));
        assert_eq!(super::xmp(b"<x:xmpmeta> never closed"), None);
        assert_eq!(super::xmp(b"</x:xmpmeta><x:xmpmeta>"), None);
        assert_eq!(super::xmp(b""), None);
    }

    /// Audit DS4: the sensor size a MEF declares, refused one row over the ceiling, accepted at it.
    #[test]
    fn tiff_size_of_a_mef() {
        let size = |w, h| {
            let mef = crate::decode::tests::audit_mef(w, h);
            let src = RawSource::new_from_slice(&mef);
            tiff_size(rawler::get_decoder(&src).unwrap().as_ref(), &src, &mef)
        };
        assert!(size(32768, 16384).is_ok());
        assert!(crate::pixel_limit::is_too_large(&size(32768, 16385).unwrap_err()));
    }

    /// The rule on the sizes of a RAF, numbers only.
    #[test]
    fn raf_sizes_checked() {
        let large = |r: Result<(), String>| r.is_err_and(|e| crate::pixel_limit::is_too_large(&e));
        assert_eq!(raf_sizes(&[(32768, 16384)], None, false), Ok(()));
        let e = raf_sizes(&[(32768, 16385)], None, false).unwrap_err();
        assert!(crate::pixel_limit::is_too_large(&e) && e.ends_with("32768 × 16385"), "{e}");
        assert!(large(raf_sizes(&[(65535, 65535)], None, false)));
        // The size of a GFX 100, 103 megapixels.
        assert_eq!(raf_sizes(&[(11808, 8754)], None, false), Ok(()));
        assert_eq!(raf_sizes(&[(11808, 8754)], None, true), Ok(()));
        // Few pixels, but a very large square once turned, on either side.
        for size in [(60000, 2), (2, 60000)] {
            assert_eq!(raf_sizes(&[size], None, false), Ok(()));
            assert!(large(raf_sizes(&[size], None, true)));
        }
        assert!(large(raf_sizes(&[(u64::MAX, 1)], None, true)));
        // Sizes that disagree: one over the ceiling is enough, wherever it is.
        assert!(large(raf_sizes(&[(6000, 4000), (70000, 70000)], None, false)));
        assert!(large(raf_sizes(&[(70000, 70000), (6000, 4000)], None, false)));
        // The crop.
        assert_eq!(raf_sizes(&[(6000, 4000)], Some((6000, 4000)), false), Ok(()));
        assert!(large(raf_sizes(&[(6000, 4000)], Some((65535, 65535)), false)));
        for crop in [(7000, 5000), (6001, 4000), (6000, 4001)] {
            assert_eq!(raf_sizes(&[(6000, 4000)], Some(crop), false), Err("RAF: the crop is larger than the sensor".to_string()));
            assert_eq!(raf_sizes(&[(6000, 4000)], Some(crop), true), Ok(()));
        }
        assert_eq!(raf_sizes(&[], None, false), Ok(()));
        assert_eq!(raf_sizes(&[], None, true), Ok(()));
    }

    /// The names of the cameras in rawler's list: a new rawler that changes them fails here.
    #[test]
    fn raf_rotated_cameras() {
        assert!(raf_rotated("FUJIFILM", "FinePix S5Pro"));
        assert!(raf_rotated("FUJIFILM", "DBP for GX680"));
        assert!(rawler::global_loader().get_cameras().contains_key(&("FUJIFILM".to_string(), "GFX 100".to_string(), String::new())));
        assert!(!raf_rotated("FUJIFILM", "GFX 100"));
        assert!(!raf_rotated("NOBODY", "No camera"));
    }

    /// A little-endian TIFF of one directory, its entries of type LONG; `inside` is a second
    /// directory that the tag 0xF000 of the first points to.
    fn long_tiff(entries: &[(u16, u32)], inside: &[(u16, u32)]) -> Vec<u8> {
        let directory = |entries: &[(u16, u32)]| {
            let mut out = (entries.len() as u16).to_le_bytes().to_vec();
            for (tag, value) in entries {
                out.extend([&tag.to_le_bytes()[..], &[4, 0, 1, 0, 0, 0], &value.to_le_bytes()].concat());
            }
            out.extend([0; 4]);
            out
        };
        let mut first = entries.to_vec();
        if !inside.is_empty() {
            first.push((0xF000, 8 + 2 + 12 * (entries.len() as u32 + 1) + 4));
        }
        let mut out = [&b"II*\0\x08\0\0\0"[..], &directory(&first)].concat();
        if !inside.is_empty() {
            out.extend(directory(inside));
        }
        out
    }

    /// The block of a RAF: each tag with its two u16, height first.
    fn raf_block(entries: &[(u16, [u16; 2])]) -> Vec<u8> {
        let mut out = (entries.len() as u32).to_be_bytes().to_vec();
        for (tag, [h, w]) in entries {
            out.extend([tag.to_be_bytes(), [0, 4], h.to_be_bytes(), w.to_be_bytes()].concat());
        }
        out
    }

    /// A decoder that only says the format of its file, and the boxes of a CR3: `tiff_size` asks
    /// nothing else of it.
    pub(crate) struct Says(pub rawler::decoders::FormatHint, pub rawler::formats::bmff::FileBox);

    impl rawler::decoders::Decoder for Says {
        fn raw_image(&self, _: &RawSource, _: &RawDecodeParams, _: bool) -> rawler::Result<rawler::RawImage> {
            unreachable!("no picture is asked for")
        }
        fn raw_metadata(&self, _: &RawSource, _: &RawDecodeParams) -> rawler::Result<rawler::decoders::RawMetadata> {
            unreachable!("no metadata is asked for")
        }
        fn format_dump(&self) -> rawler::analyze::FormatDump {
            assert_eq!(self.0, rawler::decoders::FormatHint::CR3, "the dump of the others is a todo!()");
            rawler::analyze::FormatDump::Cr3(rawler::decoders::cr3::Cr3Format { filebox: self.1.clone() })
        }
        fn format_hint(&self) -> rawler::decoders::FormatHint {
            self.0
        }
    }

    /// `tiff_size` of a fake RAF header, a few hundred bytes with no camera name, no maker note and
    /// no picture: rawler does not take it for a RAF, and none of its decoders is given it. A part
    /// that is empty has a pointer past the end.
    fn fake_raf_size(main: &[u8], block: &[u8], fuji: &[u8]) -> Result<(), String> {
        let mut raf = vec![0u8; 120];
        raf[..16].copy_from_slice(b"FUJIFILMCCD-RAW ");
        // The main TIFF is 12 bytes after its pointer (the header of the JPEG around it).
        for (at, part, before) in [(84, main, 12), (92, block, 0), (100, fuji, 0)] {
            let start = if part.is_empty() { 0x00FF_FFFF } else { raf.len() as u32 - before };
            raf[at..at + 4].copy_from_slice(&start.to_be_bytes());
            raf.extend(part);
        }
        tiff_size(&Says(rawler::decoders::FormatHint::RAF, Default::default()), &RawSource::new_from_slice(&raf), &raf)
    }

    /// The size rawler uses is looked at, wherever the RAF declares it, and only that one.
    #[test]
    fn raf_size_of_fake_headers() {
        let refused = |r: Result<(), String>, size: &str| {
            let e = r.unwrap_err();
            assert!(crate::pixel_limit::is_too_large(&e) && e.ends_with(size), "{e}");
        };
        // 0xF007, where the data of the sensor is, makes a directory the one rawler takes.
        let data = (0xF007, 0);
        let (small, huge) = ([(0xF001, 6000), (0xF002, 4000), data], [(0xF001, 70000), (0xF002, 70001), data]);
        let (small_block, huge_block) = (raf_block(&[(0x100, [4000, 6000])]), raf_block(&[(0x100, [65534, 65535])]));
        // Only the block has it: no Fujifilm TIFF, or one that does not say it.
        refused(fake_raf_size(&[], &huge_block, &[]), "65535 × 65534");
        refused(fake_raf_size(&[], &huge_block, &long_tiff(&[], &[data])), "65535 × 65534");
        refused(fake_raf_size(&[], &[], &long_tiff(&[], &huge)), "70000 × 70001");
        assert_eq!(fake_raf_size(&[], &small_block, &long_tiff(&[], &small)), Ok(()));
        // The two disagree: the block's does not count.
        refused(fake_raf_size(&[], &small_block, &long_tiff(&[], &huge)), "70000 × 70001");
        assert_eq!(fake_raf_size(&[], &huge_block, &long_tiff(&[], &small)), Ok(()));
        // The main TIFF comes first, when it says where the data is.
        refused(fake_raf_size(&long_tiff(&huge, &[]), &small_block, &long_tiff(&[], &small)), "70000 × 70001");
        assert_eq!(fake_raf_size(&long_tiff(&small, &[]), &huge_block, &long_tiff(&[], &huge)), Ok(()));
        // A width with no height: rawler gives an error before it asks for memory.
        assert_eq!(fake_raf_size(&[], &[], &long_tiff(&[], &[huge[0], data])), Ok(()));
    }

    /// The crop of a RAF, against the size rawler uses.
    #[test]
    fn raf_crop_of_fake_headers() {
        let sized = |full, crop| raf_block(&[(0x100, full), (0x110, [16, 72]), (0x111, crop)]);
        let e = fake_raf_size(&[], &sized([4000, 6000], [65534, 65535]), &[]).unwrap_err();
        assert!(crate::pixel_limit::is_too_large(&e) && e.ends_with("65535 × 65534"), "{e}");
        assert_eq!(fake_raf_size(&[], &sized([4000, 6000], [5000, 7000]), &[]), Err(RAF_CROP.to_string()));
        // It fits in the Fujifilm TIFF's size, which rawler uses, and not in the block's.
        let fuji = |w, h| long_tiff(&[], &[(0xF001, w), (0xF002, h), (0xF007, 0)]);
        assert_eq!(fake_raf_size(&[], &sized([4000, 6000], [5000, 7000]), &fuji(7200, 5100)), Ok(()));
        assert_eq!(fake_raf_size(&[], &sized([5100, 7200], [5000, 7000]), &fuji(6000, 4000)), Err(RAF_CROP.to_string()));
        // Without where it starts, rawler does not use it.
        assert_eq!(fake_raf_size(&[], &raf_block(&[(0x100, [4000, 6000]), (0x111, [5000, 7000])]), &[]), Ok(()));
        // The numbers of an X-T4.
        assert_eq!(fake_raf_size(&[], &sized([4182, 6384], [4160, 6240]), &fuji(6384, 4182)), Ok(()));
    }

    /// Headers cut short or pointing nowhere declare no size, and nothing panics.
    #[test]
    fn raf_size_of_broken_headers() {
        for bytes in [&b""[..], &[0; 50], &[0xFF; 50], &[0; 104], &[0xFF; 104]] {
            assert_eq!(raf_size(&RawSource::new_from_slice(bytes)), Ok(()));
        }
        assert_eq!(fake_raf_size(&[], &[], &[]), Ok(()));
        // More entries than a RAF block may have, then one cut short.
        let mut many = raf_block(&[(0x100, [65535, 65535])]);
        many[..4].copy_from_slice(&4001u32.to_be_bytes());
        assert_eq!(fake_raf_size(&[], &many, &[]), Ok(()));
        many[..4].copy_from_slice(&2u32.to_be_bytes());
        assert_eq!(fake_raf_size(&[], &many, &[]), Ok(()));
    }

    /// Every RAW file under `EYECANSEE_SAMPLES`, by name.
    pub(crate) fn raw_samples() -> Vec<std::path::PathBuf> {
        let mut dirs = vec![std::path::PathBuf::from(std::env::var("EYECANSEE_SAMPLES").expect("EYECANSEE_SAMPLES not set"))];
        let mut found = Vec::new();
        while let Some(d) = dirs.pop() {
            let (below, files): (Vec<_>, Vec<_>) = std::fs::read_dir(d).unwrap().map(|e| e.unwrap().path()).partition(|p| p.is_dir());
            dirs.extend(below);
            found.extend(files.into_iter().filter(|p| crate::decode::is_raw(&p.to_string_lossy())));
        }
        assert!(!found.is_empty(), "no RAW file");
        found.sort();
        found
    }

    /// A RAF refused for its crop still shows a picture: the real ones, with a crop two pixels
    /// wider than the sensor written in the copy in memory.
    #[test]
    #[ignore = "the private collection: EYECANSEE_SAMPLES"]
    fn raf_crop_refused_live() {
        for p in raw_samples().into_iter().filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("raf"))) {
            let mut bytes = std::fs::read(&p).unwrap();
            let block = u32_at(&bytes, 92, false).unwrap() as usize;
            // The entries of the block: tag, length, then height and width.
            let width_of = |tag: u16| {
                let what = [tag.to_be_bytes(), [0, 4]].concat();
                block + crate::binary::find(&bytes[block..block + 400], &what).unwrap() + 6
            };
            let (full, crop) = (width_of(0x100), width_of(0x111));
            let wider = u16_at(&bytes, full, false).unwrap() + 2;
            bytes[crop..crop + 2].copy_from_slice(&wider.to_be_bytes());
            assert_eq!(raf_size(&RawSource::new_from_slice(&bytes)), Err(RAF_CROP.to_string()), "{}", p.display());
            let own = preview(&bytes).unwrap();
            let shown = crate::decode::decode_full(&bytes, "x.raf").unwrap();
            println!("{} the camera's {}x{}, shown {}x{}", p.display(), own.width(), own.height(), shown.width(), shown.height());
        }
    }

    /// No RAW file of the private collection is refused by `tiff_size`, every RAW under it:
    /// `EYECANSEE_SAMPLES=…/notes/test-files cargo test tiff_size_live -- --ignored --nocapture`
    #[test]
    #[ignore = "the private collection: EYECANSEE_SAMPLES"]
    fn tiff_size_live() {
        let (mut seen, mut rafs) = (0, 0);
        for p in raw_samples() {
            let bytes = std::fs::read(&p).unwrap();
            let src = RawSource::new_from_slice(&bytes);
            let Ok(decoder) = rawler::get_decoder(&src) else { continue };
            println!("{:?} {}", decoder.format_hint(), p.display());
            assert_eq!(tiff_size(decoder.as_ref(), &src, &bytes), Ok(()), "{}", p.display());
            seen += 1;
            rafs += usize::from(decoder.format_hint() == rawler::decoders::FormatHint::RAF);
        }
        println!("{seen} RAW files, {rafs} of them RAF");
        assert!(seen > 0 && rafs > 0);
    }

    /// The start of a CRW (`view_memory::HEAD` bytes of a larger file), whose directory rawler
    /// reads from its last 4 bytes: the size of a DNG is not asked of it, no panic (the phone's
    /// reading times stopped on one, 21/11/2026). A TIFF cut short is no DNG either.
    #[test]
    fn dng_pixels_of_a_start() {
        let mut crw = vec![0u8; 1024];
        crw[..14].copy_from_slice(b"II\x1a\0\0\0HEAPCCDR");
        crw[1020..].copy_from_slice(&[0xF9; 4]);
        assert_eq!(dng_pixels(&crw), None);
        let mut tif = vec![0u8; 1024];
        tif[..8].copy_from_slice(b"II*\0\xF0\xFF\xFF\x7F");
        assert_eq!(dng_pixels(&tif), None);
        assert_eq!(dng_pixels(b"II"), None);
    }

    /// Degrees, minutes and seconds as the RAW copy (`placed`) and the other photos'
    /// (`exif_place::placed`) write them: the same numbers, a second in thousandths, the side
    /// apart; seconds that round to 60 are a minute more, and minutes that reach 60 a degree
    /// more (`10° 59' 60"` was written for 10.99999999, `20' 60"` for 10.35).
    #[test]
    fn degrees_minutes_seconds_written_alike() {
        let rationals = |v: &Value| match v {
            Value::Rational(r) => r.iter().map(|r| (r.num, r.denom)).collect::<Vec<_>>(),
            other => panic!("{other:?}"),
        };
        // Made-up angles, of no place.
        let cases = [
            (12.345678, [(12, 1), (20, 1), (44441, 1000)]),
            (-12.875, [(12, 1), (52, 1), (30000, 1000)]),
            (0.0, [(0, 1), (0, 1), (0, 1000)]),
            (-0.0, [(0, 1), (0, 1), (0, 1000)]),
            (10.99999999, [(11, 1), (0, 1), (0, 1000)]),
            (-10.99999999, [(11, 1), (0, 1), (0, 1000)]),
            // A whole number of minutes whose fraction falls just under it (20.999999999').
            (10.35, [(10, 1), (21, 1), (0, 1000)]),
            (-10.35, [(10, 1), (21, 1), (0, 1000)]),
            // 59.9999995" is a minute more; 59.9994" stays 59.999".
            (10.0 + 20.0 / 60.0 + 59.999_999_5 / 3600.0, [(10, 1), (21, 1), (0, 1000)]),
            (-(10.0 + 20.0 / 60.0 + 59.999_999_5 / 3600.0), [(10, 1), (21, 1), (0, 1000)]),
            (10.0 + 20.0 / 60.0 + 59.9994 / 3600.0, [(10, 1), (20, 1), (59999, 1000)]),
            (89.9999999, [(90, 1), (0, 1), (0, 1000)]),
            (-89.9999999, [(90, 1), (0, 1), (0, 1000)]),
            (179.9999999, [(180, 1), (0, 1), (0, 1000)]),
            (-179.9999999, [(180, 1), (0, 1), (0, 1000)]),
            (179.5, [(179, 1), (30, 1), (0, 1000)]),
        ];
        let text = |v: &Value| match v {
            Value::Ascii(a) => String::from_utf8_lossy(&a.concat()).into_owned(),
            other => panic!("{other:?}"),
        };
        for (v, want) in cases {
            let sides = if v < 0.0 { ("S", "W") } else { ("N", "E") };
            let sides = (sides.0.to_string(), sides.1.to_string());
            let mut fields = Vec::new();
            placed(&mut fields, ((v, v), None));
            let found = |t: Tag| fields.iter().find(|f| f.tag == t).unwrap().value.clone();
            let raw = |t: Tag| rationals(&found(t));
            assert_eq!((raw(Tag::GPSLatitude), raw(Tag::GPSLongitude)), (want.to_vec(), want.to_vec()), "RAW, {v}");
            assert_eq!((text(&found(Tag::GPSLatitudeRef)), text(&found(Tag::GPSLongitudeRef))), sides, "RAW, {v}");
            let t = crate::exif_place::placed(&tiff(&[field(Tag::Make, ascii("M"))]), ((v, v), None)).unwrap();
            let exif = exif::Reader::new().read_raw(t).unwrap();
            let found = |t: Tag| exif.get_field(t, In::PRIMARY).unwrap().value.clone();
            let other = |t: Tag| rationals(&found(t));
            assert_eq!((other(Tag::GPSLatitude), other(Tag::GPSLongitude)), (want.to_vec(), want.to_vec()), "other photos, {v}");
            assert_eq!((text(&found(Tag::GPSLatitudeRef)), text(&found(Tag::GPSLongitudeRef))), sides, "other photos, {v}");
        }
    }

    /// The sidecar's position takes the place of the camera's (#24), as EXIF writes it.
    #[test]
    fn placed_from_the_sidecar() {
        let mut fields = vec![field(Tag::GPSLatitudeRef, ascii("N")), field(Tag::GPSLatitude, Value::Rational(vec![Rational { num: 1, denom: 1 }; 3])), field(Tag::GPSAltitude, Value::Rational(vec![Rational { num: 7, denom: 1 }])), field(Tag::Make, ascii("M"))];
        // Made-up positions, in the open sea.
        placed(&mut fields, ((12.345678, -45.17), None));
        let exif = exif::Reader::new().read_raw(tiff(&fields)).unwrap();
        let get = |t: Tag| exif.get_field(t, In::PRIMARY).unwrap().display_value().to_string();
        assert_eq!((get(Tag::GPSLatitudeRef), get(Tag::GPSLongitudeRef)), ("N".to_string(), "W".to_string()));
        assert_eq!(get(Tag::GPSLatitude), "12 deg 20 min 44.441 sec");
        assert_eq!(get(Tag::GPSLongitude), "45 deg 10 min 12 sec");
        // Without an altitude in the sidecar, the camera's stays.
        assert_eq!((get(Tag::GPSAltitude), get(Tag::Make)), ("7".to_string(), "\"M\"".to_string()));
        placed(&mut fields, ((-1.5, 2.0), Some(-12.34)));
        let exif = exif::Reader::new().read_raw(tiff(&fields)).unwrap();
        let get = |t: Tag| exif.get_field(t, In::PRIMARY).unwrap().display_value().to_string();
        assert_eq!((get(Tag::GPSLatitudeRef), get(Tag::GPSAltitude), get(Tag::GPSAltitudeRef)), ("S".to_string(), "12.34".to_string(), "below sea level".to_string()));
        assert_eq!(fields.iter().filter(|f| f.tag == Tag::GPSLatitude).count(), 1);
    }
}
