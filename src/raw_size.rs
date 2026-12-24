//! The sizes a RAW file declares outside the TIFF tags `raw_meta::tiff_size` reads, checked before
//! rawler sets aside the memory of the sensor. Each one is read where rawler 0.8.0 reads it, and
//! only there: a size it does not use refuses nothing, and one that cannot be read is left to it.
//! Two formats need nothing here: rawler does not develop a Sigma X3F at all (no memory asked for),
//! and it looks whether the data of an ARRIRAW (ARI) is enough before it sets aside its memory.

use rawler::decoders::{Decoder, FormatHint, WellKnownIFD};
use rawler::formats::bmff::{FileBox, ext_cr3::iad1::Iad1Type};
use rawler::formats::ciff::{CiffIFD, CiffTag};
use rawler::formats::tiff::{Entry, GenericTiffReader, IFD, reader::TiffReader};
use rawler::rawsource::RawSource;
use rawler::tags::TiffCommonTag;
use rayon::iter::{IntoParallelIterator, ParallelIterator};

use crate::binary::{u16_at, u32_at};

/// Width and height.
type Size = (u64, u64);

/// Every size of the file that rawler takes memory for, checked against the ceiling. `bytes` is
/// `src`, which `decoder` has just accepted.
pub(crate) fn check(decoder: &dyn Decoder, src: &RawSource, bytes: &[u8]) -> Result<(), String> {
    sizes(decoder, src, bytes).into_iter().try_for_each(|(w, h)| crate::pixel_limit::check(w, h))
}

/// The sizes `check` checks, the sensor's first.
fn sizes(decoder: &dyn Decoder, src: &RawSource, bytes: &[u8]) -> Vec<Size> {
    match decoder.format_hint() {
        FormatHint::CR2 => cr2(src),
        FormatHint::CR3 => match decoder.format_dump() {
            rawler::analyze::FormatDump::Cr3(cr3) => cr3_sizes(&cr3.filebox),
            _ => Vec::new(),
        },
        FormatHint::CRW => crw(bytes).into_iter().collect(),
        FormatHint::MRW => mrw(bytes).into_iter().collect(),
        FormatHint::IIQ => iiq(bytes).into_iter().collect(),
        FormatHint::QTK => qtk(bytes).into_iter().collect(),
        _ => Vec::new(),
    }
}

/// A DNG's two pictures that `decode::raw` asks rawler for, the sensor's and the preview, checked
/// before it sets aside their memory: the size in their tags, and that of each of their parts.
pub(crate) fn dng(decoder: &dyn Decoder, src: &RawSource, bytes: &[u8]) -> Result<(), String> {
    // Only a DNG's decoder has it.
    let Ok(Some(sensor)) = decoder.ifd(WellKnownIFD::Raw) else { return Ok(()) };
    dng_picture(&sensor, src)?;
    // The preview as rawler finds it: the first directory below the main one that says it is one.
    let Ok(tiff) = GenericTiffReader::new_with_buffer(bytes, 0, 0, None) else { return Ok(()) };
    let below = tiff.root_ifd().get_sub_ifd_all(TiffCommonTag::SubIFDs).into_iter().flatten();
    let preview = below.into_iter().find(|ifd| ifd.get_entry(TiffCommonTag::NewSubFileType).is_some_and(|e| e.force_u32(0) == 1));
    preview.map_or(Ok(()), |ifd| dng_picture(ifd, src))
}

/// The picture of a DNG's directory: its size; the size of its tiles, which rawler decodes whole;
/// and, if it is compressed as lossless JPEGs, the size each of them says in its header, as rawler
/// sets aside that much for each, many at a time, whatever the tags say. That one is compared by
/// its samples: a tile of 256 × 256 can be a JPEG of 128 × 256 with two components.
fn dng_picture(ifd: &IFD, src: &RawSource) -> Result<(), String> {
    let get = |tag| ifd.get_entry(tag).map(|e| e.force_usize(0) as u64);
    let (w, h) = (get(TiffCommonTag::ImageWidth).unwrap_or(0), get(TiffCommonTag::ImageLength).unwrap_or(0));
    crate::pixel_limit::check(w, h)?;
    let strips = ifd.has_entry(TiffCommonTag::StripOffsets);
    let (part_w, part_h) = if strips {
        (w, get(TiffCommonTag::RowsPerStrip).unwrap_or(h).min(h))
    } else {
        let tile = (get(TiffCommonTag::TileWidth).unwrap_or(0).max(1), get(TiffCommonTag::TileLength).unwrap_or(0).max(1));
        crate::pixel_limit::check(w.next_multiple_of(tile.0), h.next_multiple_of(tile.1))?;
        tile
    };
    // The JPEGs of the DNGs seen have the samples of their tile exactly: twice as many are let
    // through, and a million whatever the tile.
    let most = part_w.saturating_mul(part_h).saturating_mul(get(TiffCommonTag::SamplesPerPixel).unwrap_or(1)).saturating_mul(2).max(1 << 20);
    if get(TiffCommonTag::Compression) != Some(7) {
        return Ok(());
    }
    let parts = if strips { ifd.strip_data(src).map(|(parts, _)| parts) } else { ifd.tile_data(src) };
    // In parallel: about 0.1 ms each, and there can be thousands (384 took 35 ms one by one).
    let larger = parts.unwrap_or_default().into_par_iter().filter_map(ljpeg).find_first(|(w, h)| w * h > most);
    larger.map_or(Ok(()), |(w, h)| Err(crate::pixel_limit::refused(w, h)))
}

/// The side of a crop from its first to its last pixel.
fn side(first: u16, last: u16) -> u64 {
    (u64::from(last) + 1).saturating_sub(first.into())
}

/// Canon CR2: the size in the lossless JPEG of the sensor, and the crop (SensorInfo in the maker
/// note), whose memory is set aside before rawler looks whether it fits in the sensor.
fn cr2(src: &RawSource) -> Vec<Size> {
    use rawler::decoders::cr2::Cr2MakernoteTag::SensorInfo;
    // As rawler's decoder reads the file again, with the directory of Kodak's tags.
    let Ok(tiff) = GenericTiffReader::new(&mut src.reader(), 0, 0, None, &[33424]) else { return Vec::new() };
    let root = tiff.root_ifd();
    let exif = root.sub_ifds().get(&TiffCommonTag::ExifIFDPointer.into()).and_then(|ifds| ifds.first()).unwrap_or(root);
    let note = exif.get_entry(TiffCommonTag::Makernote).and_then(Entry::offset);
    let note = note.and_then(|at| tiff.parse_ifd(&mut src.reader(), at as u32, 0, 0, exif.endian, &[]).ok());
    let number = |e: &Entry| e.value.get_usize(0).ok().flatten().unwrap_or(0) as u64;
    let mut sensors = cr2_sensors(&tiff, TiffCommonTag::Cr2Id);
    if sensors.is_empty() {
        sensors = cr2_sensors(&tiff, TiffCommonTag::CFAPattern);
    }
    let starts: Vec<u64> = if sensors.is_empty() {
        // The first EOS-1D write it in the maker note.
        note.iter().filter_map(|n| n.get_entry(TiffCommonTag::Cr2OldOffset)).map(number).collect()
    } else {
        sensors.iter().filter_map(|ifd| ifd.get_entry(TiffCommonTag::StripOffsets)).map(number).collect()
    };
    let mut sizes: Vec<Size> = starts.into_iter().filter_map(|at| ljpeg(src.subview_until_eof(at).ok()?)).collect();
    if let Some(Entry { value: rawler::formats::tiff::Value::Short(v), .. }) = note.as_ref().and_then(|n| n.get_entry(SensorInfo))
        && let Some(&[left, top, right, bottom]) = v.get(5..9)
    {
        sizes.push((side(left, right), side(top, bottom)));
    }
    sizes
}

/// The directories rawler can take as the one with `tag`: the first directory that has it, else
/// those below the first that has it there. Which of these comes first can change from a run to
/// the next (a `HashMap`): all of them.
fn cr2_sensors(tiff: &GenericTiffReader, tag: TiffCommonTag) -> Vec<&IFD> {
    let below = |ifd: &'_ IFD| -> bool { ifd.sub_ifds().values().flatten().any(|i| i.has_entry(tag)) };
    match tiff.chains().iter().find(|ifd| ifd.has_entry(tag) || below(ifd)) {
        Some(ifd) if ifd.has_entry(tag) => vec![ifd],
        Some(ifd) => ifd.sub_ifds().values().flatten().filter(|i| i.has_entry(tag)).collect(),
        None => Vec::new(),
    }
}

/// The samples of a lossless JPEG, a row and in height: only its header is read.
fn ljpeg(stream: &[u8]) -> Option<Size> {
    let jpeg = rawler::decompressors::ljpeg::LjpegDecompressor::new(stream).ok()?;
    Some((jpeg.width() as u64, jpeg.height() as u64))
}

/// Canon CR3: the sensor's size (box CMP1) in the track of the RAW picture, and the crop of a film
/// frame (box IAD1, the small one). The crop of a photo is looked at by rawler itself.
fn cr3_sizes(file: &FileBox) -> Vec<Size> {
    // The kind of the full RAW picture in the list of the tracks (box CCTP), counted from 1.
    let track = file.moov.cr3desc.as_ref().and_then(|d| d.cctp.ccdts.iter().find(|c| c.image_type == 0));
    let Some(track) = track.and_then(|c| c.trak_index.checked_sub(1)) else { return Vec::new() };
    cr3_track(file, track as usize)
}

fn cr3_track(file: &FileBox, track: usize) -> Vec<Size> {
    let Some(craw) = file.moov.traks.get(track).and_then(|t| t.mdia.minf.stbl.stsd.craw.as_ref()) else { return Vec::new() };
    let sensor = craw.cmp1.as_ref().map(|c| (c.f_width.into(), c.f_height.into()));
    let crop = craw.cdi1.as_ref().and_then(|c| match &c.iad1.iad1_type {
        Iad1Type::Small(c) => Some((side(c.crop_left_offset, c.crop_right_offset), side(c.crop_top_offset, c.crop_bottom_offset))),
        Iad1Type::Big(_) => None,
    });
    sensor.into_iter().chain(crop).collect()
}

/// Canon CRW: SensorInfo, 16-bit numbers, the width in the second and the height in the third.
fn crw(bytes: &[u8]) -> Option<Size> {
    let ciff = CiffIFD::new(bytes, u32_at(bytes, 2, true)? as usize, bytes.len(), 1).ok()?;
    let info = ciff.find_entry(CiffTag::SensorInfo)?;
    Some((u16_at(&info.data, 2, true)?.into(), u16_at(&info.data, 4, true)?.into()))
}

/// Minolta MRW: the block PRD, the last one if there are more, among the blocks (name, length,
/// data) after an 8-byte header.
fn mrw(bytes: &[u8]) -> Option<Size> {
    // The sums wrap around as rawler's do in a release build.
    let length = |at| Some(u32_at(bytes, at, false)?.wrapping_add(8) as usize);
    let (end, mut at, mut size) = (length(4)?, 8, None);
    while at + 20 < end {
        if bytes.get(at..at + 4)? == b"\0PRD" {
            size = Some((u16_at(bytes, at + 18, false)?.into(), u16_at(bytes, at + 16, false)?.into()));
        }
        at += length(at + 4).filter(|l| *l > 0)?;
    }
    size
}

/// Phase One and Leaf IIQ: tags 0x108 and 0x109 of the maker note, which starts at byte 8, where
/// its own offsets count from: at its byte 8 where its directory is, then a count, 4 bytes, and
/// the entries (tag, type, length, value).
fn iiq(bytes: &[u8]) -> Option<Size> {
    let directory = (u32_at(bytes, 16, true)? as usize).checked_add(8)?;
    let count = u32_at(bytes, directory, true)? as usize;
    let (mut width, mut height) = (None, None);
    for entry in bytes.get(directory + 8..)?.as_chunks::<16>().0.iter().take(count) {
        let number = |at| u32_at(entry, at, true);
        let value = match number(4)? {
            2 | 4 => number(12)?,
            // A text: no number for rawler either.
            1 => 0,
            _ => continue,
        };
        match number(0)? {
            0x108 => width = Some(value.into()),
            0x109 => height = Some(value.into()),
            _ => {}
        }
    }
    Some((width?, height?))
}

/// Apple QuickTake: height and width, big-endian, at byte 544.
fn qtk(bytes: &[u8]) -> Option<Size> {
    Some((u16_at(bytes, 546, false)?.into(), u16_at(bytes, 544, false)?.into()))
}

#[cfg(test)]
pub(crate) mod tests {
    use rawler::formats::bmff::ext_cr3::{ccdt::CcdtBox, cdi1::Cdi1Box, cmp1::Cmp1Box, cr3desc::Cr3DescBox, craw::CrawBox, iad1::*};
    use rawler::formats::bmff::{BoxHeader, trak::TrakBox};

    use super::*;
    use crate::binary::entry;
    use crate::raw_meta::tests::{Says, ciff, heap, raw_samples};

    /// `tiff_size` of a fake header, less than a kilobyte with no camera name and no picture: only
    /// our check is given it, never a decoder of rawler.
    fn size(format: FormatHint, bytes: &[u8]) -> Result<(), String> {
        crate::raw_meta::tiff_size(&Says(format, FileBox::default()), &RawSource::new_from_slice(bytes), bytes)
    }

    fn refused(r: Result<(), String>, size: &str) {
        let e = r.unwrap_err();
        assert!(crate::pixel_limit::is_too_large(&e) && e.ends_with(&format!("\u{1}{size}")), "{e}");
    }

    /// The header of a lossless JPEG of `parts` components, up to where its data would start.
    fn ljpeg_head(w: u16, h: u16, parts: u8) -> Vec<u8> {
        let mut out = [&[0xFF, 0xD8, 0xFF, 0xC3, 0, 8 + 3 * parts, 14][..], &h.to_be_bytes(), &w.to_be_bytes(), &[parts]].concat();
        out.extend((1..=parts).flat_map(|id| [id, 0x11, 0]));
        out.extend([0xFF, 0xDA, 0, 6 + 2 * parts, parts]);
        out.extend((1..=parts).flat_map(|id| [id, 0]));
        out.extend([1, 0, 0]);
        out
    }

    /// A little-endian directory: tag, type, count, value; then where the next one is.
    pub(crate) fn directory(entries: &[(u16, u16, u32, u32)], next: u32) -> Vec<u8> {
        let mut out = (entries.len() as u16).to_le_bytes().to_vec();
        out.extend(entries.iter().flat_map(|&(tag, kind, count, value)| entry(tag, kind, count, value.to_le_bytes(), true)));
        out.extend(next.to_le_bytes());
        out
    }

    /// A DNG of one directory with `tags` (type 4, one value) and Compression 7, and after it a
    /// lossless JPEG's header, `jpeg`, as its only part (`at`: StripOffsets or TileOffsets).
    fn dng_file(tags: &[(u16, u32)], at: u16, jpeg: &[u8]) -> Vec<u8> {
        let start = 8 + 2 + 12 * (tags.len() as u32 + 4) + 4;
        let count = if at == 0x111 { 0x117 } else { 0x145 };
        let mut all: Vec<(u16, u16, u32, u32)> = tags.iter().map(|&(tag, value)| (tag, 4, 1, value)).collect();
        // Compression, where the part is and its length, DNGVersion.
        all.extend([(0x103, 3, 1, 7), (at, 4, 1, start), (count, 4, 1, jpeg.len() as u32), (0xC612, 1, 4, 1)]);
        all.sort_unstable();
        [&b"II*\0\x08\0\0\0"[..], &directory(&all, 0), jpeg].concat()
    }

    fn dng_check(bytes: &[u8]) -> Result<(), String> {
        let src = RawSource::new_from_slice(bytes);
        let decoder = crate::raw_meta::raw_decoder(&src).unwrap();
        assert_eq!(decoder.format_hint(), FormatHint::DNG);
        dng(decoder.as_ref(), &src, bytes)
    }

    /// A DNG whose tags say a small picture: a lossless JPEG in it that says much more than its
    /// tile or strip holds is refused, with the JPEG's size; one with the same samples otherwise
    /// arranged, or a bit more of them, is not. Tiles larger than any picture are refused too.
    #[test]
    fn dng_parts() {
        const TILES: [(u16, u32); 5] = [(0x100, 4000), (0x101, 3000), (0x115, 1), (0x142, 1024), (0x143, 1024)];
        for (jpeg, ok) in [((512, 1024, 2), true), ((1024, 1024, 1), true), ((1024, 512, 2), true), ((1024, 1024, 2), true), ((1024, 1025, 2), false)] {
            let r = dng_check(&dng_file(&TILES, 0x144, &ljpeg_head(jpeg.0, jpeg.1, jpeg.2)));
            if ok { r.unwrap() } else { refused(r, "2048 × 1025") }
        }
        refused(dng_check(&dng_file(&TILES, 0x144, &ljpeg_head(65535, 65535, 4))), "262140 × 65535");
        // A strip: its rows, or the whole picture if it does not say them.
        let strip = [(0x100, 4000), (0x101, 3000), (0x115, 3)];
        dng_check(&dng_file(&strip, 0x111, &ljpeg_head(4000, 3000, 3))).unwrap();
        refused(dng_check(&dng_file(&strip, 0x111, &ljpeg_head(65535, 3000, 3))), "196605 × 3000");
        let rows = [&strip[..], &[(0x116, 100)][..]].concat();
        refused(dng_check(&dng_file(&rows, 0x111, &ljpeg_head(4000, 3000, 3))), "12000 × 3000");
        // A tiny tile whose JPEG is not: too little memory to refuse it.
        let tiny = [(0x100, 16), (0x101, 16), (0x115, 1), (0x142, 16), (0x143, 16)];
        dng_check(&dng_file(&tiny, 0x144, &ljpeg_head(1000, 1000, 1))).unwrap();
        // Tiles far larger than the picture: rawler makes room for whole ones.
        let wide = [(0x100, 16), (0x101, 16), (0x115, 1), (0x142, 40000), (0x143, 40000)];
        refused(dng_check(&dng_file(&wide, 0x144, &[])), "40000 × 40000");
    }

    /// The preview of a DNG (the first directory below the main one that says it is one) is
    /// checked as the sensor's picture is.
    #[test]
    fn dng_preview() {
        let file = |w| {
            let tags = [(0x100, 4, 1, 16), (0x101, 4, 1, 16), (0x103, 3, 1, 1), (0x111, 4, 1, 0), (0x14A, 4, 1, 100), (0xC612, 1, 4, 1)];
            let below = [(0xFE, 4, 1, 1), (0x100, 4, 1, w), (0x101, 4, 1, 40000), (0x103, 3, 1, 1), (0x111, 4, 1, 0)];
            let mut out = [&b"II*\0\x08\0\0\0"[..], &directory(&tags, 0)].concat();
            out.resize(100, 0);
            out.extend(directory(&below, 0));
            out
        };
        dng_check(&file(4000)).unwrap();
        refused(dng_check(&file(40000)), "40000 × 40000");
    }

    /// A CR2 of two directories, a maker note, its SensorInfo with the crop (left, top, right,
    /// bottom) and two lossless JPEGs: at `ONE` the first given, at `TWO` the second.
    fn cr2_file(first: &[(u16, u32)], second: &[(u16, u32)], note: &[(u16, u32)], crop: [u16; 4], jpegs: [&[u8]; 2]) -> Vec<u8> {
        let long = |e: &[(u16, u32)]| e.iter().map(|&(tag, value)| (tag, 4, 1, value)).collect::<Vec<_>>();
        let mut main = long(first);
        // The maker note, 100 bytes "undefined" at NOTE.
        main.push((0x927C, 7, 100, 200));
        let mut maker = long(note);
        maker.push((0xE0, 3, 9, 300));
        let info: Vec<u8> = [18, 0, 0, 1, 1].iter().chain(&crop).flat_map(|v| v.to_le_bytes()).collect();
        let mut out = vec![0; 700];
        for (at, part) in [(0, &b"II*\0\x08\0\0\0"[..]), (8, &directory(&main, 120)), (120, &directory(&long(second), 0)), (200, &directory(&maker, 0)), (300, &info), (ONE as usize, jpegs[0]), (TWO as usize, jpegs[1])] {
            out[at..at + part.len()].copy_from_slice(part);
        }
        out
    }

    const ONE: u32 = 400;
    const TWO: u32 = 550;
    const NO_CROP: [u16; 4] = [0, 0, 5999, 3999];

    /// A CR2's size is in the lossless JPEG of the directory rawler takes: the one with Cr2Id, else
    /// the one with the filter's pattern, else where the old maker note says.
    #[test]
    fn cr2_sizes() {
        let (small, huge) = (ljpeg_head(3000, 4000, 2), ljpeg_head(65000, 65001, 4));
        let (id, pattern, strip, old) = (0xC5D8, 0x828E, 0x0111, 0x0081);
        let cr2 = |first: &[(u16, u32)], second: &[(u16, u32)], note: &[(u16, u32)]| size(FormatHint::CR2, &cr2_file(first, second, note, NO_CROP, [&small, &huge]));
        assert_eq!(cr2(&[(0x0100, 1)], &[(strip, ONE), (id, 1)], &[]), Ok(()));
        refused(cr2(&[(0x0100, 1)], &[(strip, TWO), (id, 1)], &[]), "260000 × 65001");
        refused(cr2(&[(0x0100, 1)], &[(strip, TWO), (pattern, 1)], &[]), "260000 × 65001");
        refused(cr2(&[(0x0100, 1)], &[(strip, ONE)], &[(old, TWO)]), "260000 × 65001");
        // The large one is not the one rawler reads.
        assert_eq!(cr2(&[(strip, TWO), (pattern, 1)], &[(strip, ONE), (id, 1)], &[(old, TWO)]), Ok(()));
        // No JPEG there, or past the end: left to rawler.
        for at in [8, 10_000] {
            assert_eq!(cr2(&[(0x0100, 1)], &[(strip, at), (id, 1)], &[]), Ok(()));
        }
    }

    /// The crop in a CR2's maker note.
    #[test]
    fn cr2_crop() {
        let jpeg = ljpeg_head(3000, 4000, 2);
        let cr2 = |crop| size(FormatHint::CR2, &cr2_file(&[(0x0111, ONE), (0xC5D8, 1)], &[(0x0100, 1)], &[], crop, [&jpeg, &[]]));
        assert_eq!(cr2(NO_CROP), Ok(()));
        refused(cr2([10, 0, 65535, 65535]), "65526 × 65536");
        assert_eq!(cr2([100, 100, 0, 0]), Ok(()));
    }

    /// The boxes of a CR3 with a small first track and the RAW picture of `w` × `h` in the second.
    fn cr3_file(w: u32, h: u32, crop: Option<Iad1Type>) -> FileBox {
        let cmp1 = |f_width, f_height| Cmp1Box {
            header: BoxHeader::default(),
            unknown1: 0,
            header_size: 0,
            version: 0x100,
            version_sub: 0,
            f_width,
            f_height,
            tile_width: f_width,
            tile_height: f_height,
            n_bits: 14,
            n_planes: 4,
            cfa_layout: 0,
            enc_type: 0,
            image_levels: 0,
            has_tile_cols: 0,
            has_tile_rows: 0,
            mdat_hdr_size: 0,
            ext_header: 0,
            median_bits: 14,
        };
        let track = |w, h, crop: Option<Iad1Type>| {
            let iad1 = |iad1_type| Iad1Box { header: BoxHeader::default(), version: 0, flags: 0, img_width: 0, img_height: 0, unknown1: 0, image_type: 0, unknown2: 0, unknown3: 0, iad1_type };
            let cdi1 = crop.map(|c| Cdi1Box { header: BoxHeader::default(), version: 0, flags: 0, iad1: iad1(c) });
            let mut track = TrakBox::default();
            track.mdia.minf.stbl.stsd.craw = Some(CrawBox { cmp1: Some(cmp1(w, h)), cdi1, ..Default::default() });
            track
        };
        let mut desc = Cr3DescBox {
            header: BoxHeader::default(),
            cncv: Default::default(),
            cctp: Default::default(),
            ctbo: Default::default(),
            cmt1: rawler::formats::bmff::ext_cr3::cmt1::Cmt1Box { header: BoxHeader::default(), data: Vec::new(), tiff: Default::default() },
            cmt2: rawler::formats::bmff::ext_cr3::cmt2::Cmt2Box { header: BoxHeader::default(), data: Vec::new(), tiff: Default::default() },
            cmt3: rawler::formats::bmff::ext_cr3::cmt3::Cmt3Box { header: BoxHeader::default(), data: Vec::new(), tiff: Default::default() },
            cmt4: rawler::formats::bmff::ext_cr3::cmt4::Cmt4Box { header: BoxHeader::default(), data: Vec::new(), tiff: Default::default() },
            thmb: Default::default(),
        };
        desc.cctp.ccdts = [(1, 1), (0, 2)].map(|(image_type, trak_index)| CcdtBox { image_type, trak_index, ..Default::default() }).into();
        let mut file = FileBox::default();
        file.moov.traks = vec![track(1624, 1080, None), track(w, h, crop)];
        file.moov.cr3desc = Some(desc);
        file
    }

    #[test]
    fn cr3_declared() {
        let size = |file| crate::raw_meta::tiff_size(&Says(FormatHint::CR3, file), &RawSource::new_from_slice(&[]), &[]);
        assert_eq!(size(cr3_file(8352, 5586, None)), Ok(()));
        refused(size(cr3_file(70000, 70001, None)), "70000 × 70001");
        // The crop of a film frame; that of a photo is checked by rawler before it is used.
        let small = |right| Iad1Type::Small(Iad1Small { crop_left_offset: 10, crop_right_offset: right, crop_bottom_offset: 65535, ..Default::default() });
        refused(size(cr3_file(8352, 5586, Some(small(65535)))), "65526 × 65536");
        assert_eq!(size(cr3_file(8352, 5586, Some(small(1000)))), Ok(()));
        let big = Iad1Big { crop_right_offset: 65535, crop_bottom_offset: 65535, ..Default::default() };
        assert_eq!(size(cr3_file(8352, 5586, Some(Iad1Type::Big(big)))), Ok(()));
        // Another track, huge, that is not the RAW picture; then no such track at all.
        let mut other = cr3_file(8352, 5586, None);
        other.moov.traks[0] = cr3_file(70000, 70001, None).moov.traks.remove(1);
        assert_eq!(size(other.clone()), Ok(()));
        other.moov.cr3desc.as_mut().unwrap().cctp.ccdts[1].trak_index = 0;
        assert_eq!(size(other.clone()), Ok(()));
        other.moov.cr3desc.as_mut().unwrap().cctp.ccdts[1].trak_index = 9;
        assert_eq!(size(other), Ok(()));
    }

    /// SensorInfo in a heap below the root's, as in the files of the cameras.
    #[test]
    fn crw_declared() {
        let crw = |w: u16, h: u16| {
            let info: Vec<u8> = [12, w, h].iter().flat_map(|v| v.to_le_bytes()).collect();
            let props = heap(&info, &[(0x1031, info.len() as u32, 0)]);
            size(FormatHint::CRW, &ciff(&heap(&props, &[(0x300a, props.len() as u32, 0)])))
        };
        assert_eq!(crw(3152, 2068), Ok(()));
        refused(crw(65535, 65534), "65535 × 65534");
    }

    #[test]
    fn mrw_declared() {
        let block = |name: &[u8; 4], data: &[u8]| [&name[..], &(data.len() as u32).to_be_bytes(), data].concat();
        let prd = |w: u16, h: u16| block(b"\0PRD", &[&[0; 8][..], &h.to_be_bytes(), &w.to_be_bytes(), &[0; 12]].concat());
        let mrw = |blocks: &[Vec<u8>]| {
            let blocks = [blocks.concat(), block(b"\0TTW", &[0; 40])].concat();
            size(FormatHint::MRW, &[&b"\0MRM"[..], &(blocks.len() as u32).to_be_bytes(), &blocks].concat())
        };
        assert_eq!(mrw(&[prd(2568, 1966)]), Ok(()));
        refused(mrw(&[prd(65535, 65534)]), "65535 × 65534");
        // The last one counts.
        refused(mrw(&[prd(2568, 1966), prd(65535, 65534)]), "65535 × 65534");
        assert_eq!(mrw(&[prd(65535, 65534), prd(2568, 1966)]), Ok(()));
        // A block whose length goes round to nothing, that would be read for ever.
        assert_eq!(size(FormatHint::MRW, &[&b"\0MRM\0\0\0\x40\0PAD\xFF\xFF\xFF\xF8"[..], &[0; 64]].concat()), Ok(()));
    }

    #[test]
    fn iiq_declared() {
        let iiq = |entries: &[[u32; 4]]| {
            let head = [&b"II*\0\x08\0\0\0"[..], &[0; 8], &12u32.to_le_bytes(), &(entries.len() as u32).to_le_bytes(), &[0; 4]].concat();
            let entries = entries.iter().flatten().flat_map(|v| v.to_le_bytes());
            size(FormatHint::IIQ, &head.into_iter().chain(entries).collect::<Vec<u8>>())
        };
        assert_eq!(iiq(&[[0x108, 4, 4, 10560], [0x109, 4, 4, 7844]]), Ok(()));
        refused(iiq(&[[0x107, 1, 4, 0], [0x109, 2, 4, 70001], [0x108, 4, 4, 70000]]), "70000 × 70001");
        // The last one counts; a type rawler does not know is skipped; a height missing is its error.
        assert_eq!(iiq(&[[0x108, 4, 4, 70000], [0x109, 4, 4, 70001], [0x108, 4, 4, 100]]), Ok(()));
        refused(iiq(&[[0x108, 4, 4, 70000], [0x109, 4, 4, 70001], [0x108, 9, 4, 100]]), "70000 × 70001");
        assert_eq!(iiq(&[[0x108, 4, 4, u32::MAX]]), Ok(()));
    }

    #[test]
    fn qtk_declared() {
        let qtk = |w: u16, h: u16| size(FormatHint::QTK, &[&[0; 544][..], &h.to_be_bytes(), &w.to_be_bytes(), &[0; 12]].concat());
        assert_eq!(qtk(640, 480), Ok(()));
        refused(qtk(65535, 65534), "65535 × 65534");
    }

    /// Headers cut short or pointing nowhere declare no size, and nothing panics (a CRW too short
    /// to be one never gets here: rawler reads all of it first).
    #[test]
    fn broken_headers() {
        for format in [FormatHint::CR2, FormatHint::CR3, FormatHint::MRW, FormatHint::IIQ, FormatHint::QTK, FormatHint::X3F, FormatHint::ARI] {
            for bytes in [&b""[..], &[0; 50], &[0xFF; 50], &[0; 600], &[0xFF; 600], b"II*\0\x08\0\0\0"] {
                // A QuickTake of 0xFF does say 65535 × 65535.
                if format == FormatHint::QTK && bytes.get(544) == Some(&0xFF) {
                    continue;
                }
                assert_eq!(size(format, bytes), Ok(()), "{format:?}");
            }
        }
    }

    /// Every RAW file of the private collection, one line each: the size of the metadata panel, the
    /// picture's size and a sum of its pixels, or its error; to compare two versions:
    /// `EYECANSEE_SAMPLES=…/notes/test-files cargo test --profile prova raw_samples_live -- --ignored --nocapture`
    #[test]
    #[ignore = "the private collection: EYECANSEE_SAMPLES"]
    fn raw_samples_live() {
        use std::hash::{DefaultHasher, Hash, Hasher};
        for p in raw_samples() {
            let name = p.file_name().unwrap().to_string_lossy();
            let bytes = std::fs::read(&p).unwrap();
            assert!(crate::raw_counts::sane(&bytes), "{name}");
            let header = crate::decode::header(&bytes, &name).map(|h| (h.format, h.size));
            let picture = crate::decode::decode_full(&bytes, &name).map(|i| {
                let mut sum = DefaultHasher::new();
                i.as_bytes().hash(&mut sum);
                (i.width(), i.height(), format!("{:016x}", sum.finish()))
            });
            println!("RAW {name} | {header:?} | {picture:?}");
        }
    }

    /// The first size read from the real files of these formats is that of the picture
    /// rawler gives without its pixels.
    #[test]
    #[ignore = "the private collection: EYECANSEE_SAMPLES"]
    fn declared_is_the_picture_live() {
        let mut seen = std::collections::BTreeMap::new();
        for p in raw_samples() {
            let bytes = std::fs::read(&p).unwrap();
            let src = RawSource::new_from_slice(&bytes);
            let Ok(decoder) = crate::raw_meta::raw_decoder(&src) else { continue };
            let read = sizes(decoder.as_ref(), &src, &bytes);
            let Some(&first) = read.first() else { continue };
            let raw = decoder.raw_image(&src, &Default::default(), true).unwrap();
            println!("{:?} {} {read:?}", decoder.format_hint(), p.display());
            assert_eq!(first, ((raw.width * raw.cpp) as u64, raw.height as u64), "{}", p.display());
            *seen.entry(format!("{:?}", decoder.format_hint())).or_insert(0) += 1;
        }
        println!("{seen:?}");
        assert!(["CR2", "CR3", "CRW", "MRW", "IIQ"].iter().all(|f| seen.contains_key(*f)));
    }
}
