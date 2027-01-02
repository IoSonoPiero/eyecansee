//! The metadata besides EXIF and the colour profile that an image keeps when it is written again:
//! XMP (`xmp.rs`) and the Photoshop block with the IPTC, read from every format EyeCanSee writes
//! back (and from HEIC and PSD) and put in the containers of the new file: JPEG segments, PNG
//! chunks, TIFF tags. Also the EXIF of a TIFF, which needs directories of its own.

use std::io::Cursor;

/// Photoshop resources that describe the original's pixels: its thumbnails (1033, 1036), grid and
/// guides (1032), slices (1050). Left out of the file written; the rest (IPTC, copyright flag,
/// URL, resolution…) stays.
const PIXEL_RESOURCES: [u16; 4] = [1032, 1033, 1036, 1050];
/// IPTC-IIM inside a Photoshop block.
const IPTC: u16 = 1028;
/// MD5 of the IPTC-IIM, kept by Photoshop to know whether the XMP still matches it.
const IPTC_DIGEST: u16 = 1061;
/// Copies of the EXIF and of the XMP that Photoshop keeps in its block, besides the ones every
/// program reads.
const EXIF_COPIES: [u16; 2] = [1058, 1059];
const XMP_COPY: u16 = 1060;
pub const JPEG_XMP: &[u8] = b"http://ns.adobe.com/xap/1.0/\0";
/// The largest XMP packet a JPEG segment holds after `JPEG_XMP`.
pub const JPEG_XMP_MAX: usize = 65533 - JPEG_XMP.len();
pub const JPEG_PHOTOSHOP: &[u8] = b"Photoshop 3.0\0";
/// Name of the segments of a JPEG's extended XMP (XMP specification, part 3): the part of an XMP
/// too large for one segment, named in the main packet by its GUID (`xmpNote:HasExtendedXMP`).
pub const JPEG_XMP_EXT: &[u8] = b"http://ns.adobe.com/xmp/extension/\0";

/// The resources of a Photoshop block: id and the whole resource (header and padding included).
fn resources(irb: &[u8]) -> Vec<(u16, &[u8])> {
    let mut v = Vec::new();
    let mut i = 0;
    while let Some(head) = irb.get(i..i + 7) {
        // "8BIM", or older signatures of the same layout.
        let id = u16::from_be_bytes([head[4], head[5]]);
        let name = head[6] as usize;
        let at = i + 6 + (1 + name).next_multiple_of(2);
        let Some(size) = irb.get(at..at + 4).map(|s| u32::from_be_bytes([s[0], s[1], s[2], s[3]]) as usize) else { break };
        let end = (at + 4).saturating_add(size.next_multiple_of(2)).min(irb.len());
        if at + 4 + size > irb.len() {
            break;
        }
        v.push((id, &irb[i..end]));
        i = end;
    }
    v
}

/// The Photoshop block without the resources about the original's pixels; `None` if nothing else.
pub fn fit_irb(irb: &[u8]) -> Option<Vec<u8>> {
    let kept: Vec<u8> = resources(irb).into_iter().filter(|(id, _)| !PIXEL_RESOURCES.contains(id)).flat_map(|(_, r)| r.to_vec()).collect();
    (!kept.is_empty()).then_some(kept)
}

/// The Photoshop block of a picture the editor changed: only the resources known to hold no picture
/// (resolution 1005, copyright flag 1034 and address 1035, the IPTC without its preview and its
/// digest). The others may: a copy of the EXIF (1058) or of the XMP (1060), what a plug-in keeps.
pub fn irb_without_pictures(irb: &[u8]) -> Option<Vec<u8>> {
    let old = iim(irb).unwrap_or_default();
    let new = crate::meta_strip::iim_without_pictures(old);
    let kept: Vec<u8> = resources(irb)
        .into_iter()
        .flat_map(|(id, r)| match id {
            IPTC if !new.is_empty() => resource(IPTC, &new),
            // Still current of the IPTC written, if it was.
            IPTC_DIGEST if data(r).is_some_and(|d| digest_current(old, d)) => resource(IPTC_DIGEST, &md5::compute(&new).0),
            1005 | 1034 | 1035 | IPTC_DIGEST => r.to_vec(),
            _ => Vec::new(),
        })
        .collect();
    (!kept.is_empty()).then_some(kept)
}

/// The IPTC-IIM of a Photoshop block.
pub fn iim(irb: &[u8]) -> Option<&[u8]> {
    resources(irb).into_iter().find(|(id, _)| *id == IPTC).and_then(|(_, r)| data(r))
}

/// The data of the resource `id` of a Photoshop block.
pub(crate) fn resource_data(irb: &[u8], id: u16) -> Option<&[u8]> {
    resources(irb).into_iter().find(|(i, _)| *i == id).and_then(|(_, r)| data(r))
}

/// The data of one resource (`resources`).
fn data(r: &[u8]) -> Option<&[u8]> {
    let at = 6 + (1 + r[6] as usize).next_multiple_of(2);
    let size = u32::from_be_bytes(r[at..at + 4].try_into().ok()?) as usize;
    r.get(at + 4..at + 4 + size)
}

/// The IPTC-IIM for a TIFF and its Photoshop block, as Photoshop writes them: the IIM padded with
/// zeros to a multiple of 4 bytes (the tag is a list of LONGs), the same in the block, and the
/// digest made that of the padded IIM, if it was that of the IIM (a digest already out of date
/// stays, it says the XMP may not match). exiftool computes it before padding the IIM of a TIFF,
/// so a digest of the IIM without its padding (up to 3 zeros at the end) is current too. `None`
/// without IPTC.
pub fn tiff_iptc(irb: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
    let old = iim(irb)?;
    let pad = |iim: &[u8]| [iim, &[0; 3][..(4 - iim.len() % 4) % 4]].concat();
    let padded = pad(old);
    let block = resources(irb)
        .into_iter()
        .flat_map(|(id, r)| match id {
            // Each with its own fields: a block may have two.
            IPTC => data(r).map_or_else(|| r.to_vec(), |iim| resource(IPTC, &pad(iim))),
            IPTC_DIGEST if data(r).is_some_and(|d| digest_current(old, d)) => resource(IPTC_DIGEST, &md5::compute(&padded).0),
            _ => r.to_vec(),
        })
        .collect();
    Some((padded, block))
}

/// The Photoshop block without the place (#55): out of every IPTC in it, and without its copies of
/// the EXIF and of the XMP, whose true ones are written beside the block; the other resources as they were.
/// The IPTC digest goes with a change of the IPTC (it would say another program changed it).
/// `None` if nothing is left.
pub fn irb_without_place(irb: &[u8]) -> Option<Vec<u8>> {
    let all = resources(irb);
    // The new IPTC of one that has the place.
    let changed = |id: u16, r: &[u8]| data(r).filter(|d| id == IPTC && crate::meta_strip::iim_has_place(d)).map(crate::meta_strip::iim_without_place);
    let digest_goes = all.iter().any(|&(id, r)| changed(id, r).is_some());
    let kept: Vec<u8> = all
        .into_iter()
        .flat_map(|(id, r)| match changed(id, r) {
            Some(new) if new.is_empty() => Vec::new(),
            Some(new) => resource(IPTC, &new),
            None if id == XMP_COPY || EXIF_COPIES.contains(&id) || (id == IPTC_DIGEST && digest_goes) => Vec::new(),
            None => r.to_vec(),
        })
        .collect();
    (!kept.is_empty()).then_some(kept)
}

/// Whether the Photoshop block says where the photo was taken, in one of the parts
/// `irb_without_place` cleans or leaves out; a copy of the EXIF or of the XMP that cannot be read
/// counts, as for `Original::has_place`.
pub fn irb_has_place(irb: &[u8]) -> bool {
    use crate::meta_strip::{exif_has_position, exif_without_gps, iim_has_place};
    resources(irb).into_iter().filter_map(|(id, r)| Some((id, data(r)?))).any(|(id, d)| match id {
        IPTC => iim_has_place(d),
        XMP_COPY => crate::xmp::has_place(d),
        id if EXIF_COPIES.contains(&id) => exif_has_position(d) || !exif_without_gps(&mut d.to_vec()),
        _ => false,
    })
}

/// Whether `digest` (the Photoshop resource 1061) is the MD5 of `iim` as it is, or of `iim`
/// without the up to 3 zeros that pad it in a TIFF (exiftool computes it before padding).
pub(crate) fn digest_current(iim: &[u8], digest: &[u8]) -> bool {
    let unpadded = (0..4).filter(|&k| iim.len() >= k && iim[iim.len() - k..].iter().all(|&b| b == 0)).map(|k| &iim[..iim.len() - k]);
    unpadded.map(|i| md5::compute(i).0).any(|c| c[..] == *digest)
}

/// A Photoshop block holding only `iim`.
pub fn irb_of_iim(iim: &[u8]) -> Vec<u8> {
    resource(IPTC, iim)
}

/// One resource: signature, id, empty name, size, data padded to an even length.
pub fn resource(id: u16, data: &[u8]) -> Vec<u8> {
    let mut out = b"8BIM".to_vec();
    out.extend(id.to_be_bytes());
    out.extend([0, 0]);
    out.extend((data.len() as u32).to_be_bytes());
    out.extend(data);
    if data.len() % 2 == 1 {
        out.push(0);
    }
    out
}

/// IPTC as found: a Photoshop block (JPEG, the PNG "Raw profile" of exiftool) or IPTC-IIM alone
/// (TIFF, ImageMagick), always given back as a Photoshop block.
pub fn as_irb(data: Vec<u8>) -> Option<Vec<u8>> {
    let data = data.strip_prefix(JPEG_PHOTOSHOP).map(<[u8]>::to_vec).unwrap_or(data);
    match data.first()? {
        b'8' if data.starts_with(b"8BIM") => Some(data),
        0x1C => Some(irb_of_iim(&data)),
        _ => None,
    }
}

/// The text of a PNG "Raw profile type …" chunk (ImageMagick's convention, exiftool's too): a
/// line with the name, one with the length, then the bytes in hexadecimal.
pub fn from_raw_profile(text: &[u8]) -> Option<Vec<u8>> {
    let text = std::str::from_utf8(text).ok()?;
    let mut lines = text.trim_start_matches('\n').splitn(3, '\n');
    let (_, len) = (lines.next()?, lines.next()?.trim().parse::<usize>().ok()?);
    let hex: Vec<u8> = lines.next()?.bytes().filter(u8::is_ascii_hexdigit).collect();
    let bytes: Vec<u8> = hex.as_chunks::<2>().0.iter().filter_map(|p| u8::from_str_radix(std::str::from_utf8(p).ok()?, 16).ok()).collect();
    (bytes.len() >= len).then(|| bytes[..len].to_vec())
}

fn raw_profile(name: &str, data: &[u8]) -> String {
    let hex: String = data.iter().map(|b| format!("{b:02x}")).collect();
    let lines: Vec<&str> = hex.as_bytes().chunks(72).map(|l| std::str::from_utf8(l).unwrap_or_default()).collect();
    format!("\n{name}\n{:8}\n{}\n", data.len(), lines.join("\n"))
}

/// `png` with the XMP (iTXt "XML:com.adobe.xmp", uncompressed as the XMP specification asks) and
/// the Photoshop block with the IPTC (zTXt "Raw profile type iptc") before its image data.
pub fn png_chunks(png: Vec<u8>, xmp: Option<&[u8]>, irb: Option<&[u8]>) -> Vec<u8> {
    // Chunks walked: the bytes "IDAT" may be inside an EXIF, a profile or a text before it (#219).
    let Some(at) = crate::encode::png_chunks::up_to_pixels(&png).into_iter().find(|(_, kind, _)| *kind == b"IDAT").map(|(at, ..)| at) else { return png };
    let mut extra = Vec::new();
    if let Some(xmp) = xmp {
        chunk(&mut extra, b"iTXt", &[b"XML:com.adobe.xmp\0\0\0\0\0", xmp].concat());
    }
    if let Some(irb) = irb {
        let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        let compressed = std::io::Write::write_all(&mut z, raw_profile("IPTC profile", irb).as_bytes()).and_then(|()| z.finish());
        if let Ok(z) = compressed {
            chunk(&mut extra, b"zTXt", &[b"Raw profile type iptc\0\0", z.as_slice()].concat());
        }
    }
    let mut out = png;
    out.splice(at..at, extra);
    out
}

/// A PNG chunk: length, kind, data and checksum.
pub(crate) fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    let mut crc = flate2::Crc::new();
    crc.update(kind);
    crc.update(data);
    out.extend((data.len() as u32).to_be_bytes());
    out.extend(kind);
    out.extend(data);
    out.extend(crc.sum().to_be_bytes());
}

/// A JPEG whose segments were copied from its original (lossless turn): XMP made to fit `w` × `h`
/// and the Photoshop block without the original's thumbnails. An XMP that no longer fits its
/// segment once made to fit is written again whole, split as in every JPEG written (#217), or left
/// as it was when it cannot be split.
/// `upside`: the picture was turned upside down, and the Photo Sphere tags go (`xmp::without_pano`).
pub fn fit_jpeg_segments(jpeg: &[u8], w: u32, h: u32, upside: bool) -> Vec<u8> {
    let mut out = jpeg[..2.min(jpeg.len())].to_vec();
    let mut rest = 2;
    let segments = crate::jpeg_segments::segments(jpeg);
    let main = segments.iter().find_map(|&(m, s, e)| if m == 0xE1 { jpeg[s + 4..e].strip_prefix(JPEG_XMP) } else { None });
    let fit = |x: &[u8]| if upside { crate::xmp::fit(Some(&crate::xmp::without_pano(x)), w, h, None) } else { crate::xmp::fit(Some(x), w, h, None) };
    let fitted = main.and_then(fit);
    let split = fitted.as_ref().filter(|x| x.len() > JPEG_XMP_MAX).and_then(|_| fit(&jpeg_xmp_whole(jpeg)?)).map(|x| jpeg_xmp_segments(&x)).filter(|b| !b.is_empty());
    for (marker, s, e) in segments {
        let body = &jpeg[s + 4..e];
        if let Some(bodies) = split.as_ref().filter(|_| marker == 0xE1 && (body.starts_with(JPEG_XMP) || body.starts_with(JPEG_XMP_EXT))) {
            // In place of the main packet, the new segments; the old extended part goes.
            if body.starts_with(JPEG_XMP) {
                out.extend(bodies.iter().flat_map(|b| app1(b)));
            }
            rest = e;
            continue;
        }
        let new = if marker == 0xE1 && body.starts_with(JPEG_XMP) {
            // One that has no room and cannot be split stays as it was (audit N15.d3).
            fitted.as_ref().map(|x| if x.len() <= JPEG_XMP_MAX { [JPEG_XMP, x].concat() } else { body.to_vec() })
        } else if marker == 0xED && body.starts_with(JPEG_PHOTOSHOP) {
            fit_irb(&body[JPEG_PHOTOSHOP.len()..]).map(|x| [JPEG_PHOTOSHOP, &x].concat())
        } else {
            Some(body.to_vec())
        };
        if let Some(new) = new.filter(|n| n.len() <= 65533) {
            out.extend([0xFF, marker]);
            out.extend(((new.len() + 2) as u16).to_be_bytes());
            out.extend(new);
        }
        rest = e;
    }
    out.extend_from_slice(&jpeg[rest..]);
    out
}

/// A JPEG written from its original's own segments (a lossless turn, an Ultra HDR photo's picture)
/// with the XMP of the photo's `sidecar` (#24) joined to its own, extended part included
/// (`xmp::joined`), in place of its XMP segments or after the other APP segments; split again
/// when too large for one (`jpeg_xmp_segments`).
pub fn jpeg_with_sidecar(jpeg: Vec<u8>, sidecar: &[u8]) -> Vec<u8> {
    let Ok((w, h)) = image::ImageReader::new(Cursor::new(&jpeg[..])).with_guessed_format().map_err(|_| ()).and_then(|r| r.into_dimensions().map_err(|_| ())) else { return jpeg };
    let xmp = crate::xmp::joined(jpeg_xmp_whole(&jpeg).as_deref(), sidecar, w, h);
    let new: Vec<u8> = jpeg_xmp_segments(&xmp).iter().flat_map(|b| app1(b)).collect();
    if new.is_empty() {
        return jpeg;
    }
    let segments = crate::jpeg_segments::segments(&jpeg);
    let is_xmp = |&(m, s, e): &(u8, usize, usize)| m == 0xE1 && (jpeg[s + 4..e].starts_with(JPEG_XMP) || jpeg[s + 4..e].starts_with(JPEG_XMP_EXT));
    let after_app = segments.iter().take_while(|&&(m, ..)| (0xE0..=0xEF).contains(&m)).last().map_or(2, |&(_, _, e)| e);
    let at = segments.iter().find(|x| is_xmp(x)).map_or(after_app, |&(_, s, _)| s);
    let mut out = [&jpeg[..at], &new[..]].concat();
    let mut rest = at;
    for &(_, s, e) in segments.iter().filter(|x| x.1 >= at && is_xmp(x)) {
        out.extend_from_slice(&jpeg[rest..s]);
        rest = e;
    }
    out.extend_from_slice(&jpeg[rest..]);
    match crate::exif_place::of_sidecar(sidecar) {
        Some(place) => jpeg_exif_placed(out, place),
        None => out,
    }
}

/// `jpeg` with `place` in its EXIF segment (`exif_place::placed`), as in the copies encoded again;
/// unchanged without one, or when it would not fit in a segment.
fn jpeg_exif_placed(jpeg: Vec<u8>, place: crate::raw_meta::Place) -> Vec<u8> {
    const EXIF: &[u8] = b"Exif\0\0";
    let found = crate::jpeg_segments::segments(&jpeg).into_iter().find(|&(m, s, e)| m == 0xE1 && jpeg[s + 4..e].starts_with(EXIF));
    let Some((_, s, e)) = found else { return jpeg };
    let Some(t) = crate::exif_place::placed(&jpeg[s + 4 + EXIF.len()..e], place).filter(|t| t.len() + EXIF.len() <= 65533) else { return jpeg };
    [&jpeg[..s], &app1(&[EXIF, &t].concat()), &jpeg[e..]].concat()
}

fn app1(body: &[u8]) -> Vec<u8> {
    [&[0xFF, 0xE1][..], &((body.len() + 2) as u16).to_be_bytes(), body].concat()
}

/// Each piece of an extended XMP, well under the 65458 bytes a segment leaves after its name,
/// GUID, length and offset.
const EXT_PIECE: usize = 65400;

/// The bodies of the APP1 segments holding `xmp` in a JPEG: the packet, or when it is too large
/// the main packet and the pieces of its extended part (`xmp_ext::split`); none when it cannot be
/// split.
pub fn jpeg_xmp_segments(xmp: &[u8]) -> Vec<Vec<u8>> {
    if xmp.len() <= JPEG_XMP_MAX {
        return vec![[JPEG_XMP, xmp].concat()];
    }
    let Some((main, ext)) = crate::xmp_ext::split(xmp, JPEG_XMP_MAX) else { return Vec::new() };
    let Some(guid) = ext_guid(&main).map(<[u8]>::to_vec) else { return Vec::new() };
    let full = (ext.len() as u32).to_be_bytes();
    let pieces = ext.chunks(EXT_PIECE).enumerate().map(|(k, piece)| [JPEG_XMP_EXT, &guid, &full, &((k * EXT_PIECE) as u32).to_be_bytes(), piece].concat());
    std::iter::once([JPEG_XMP, &main].concat()).chain(pieces).collect()
}

/// The XMP of a JPEG with its extended part put back into it (`xmp_ext::with_extended`); the main
/// packet alone when there is none or it cannot be read.
pub fn jpeg_xmp_whole(jpeg: &[u8]) -> Option<Vec<u8>> {
    if !jpeg.starts_with(&[0xFF, 0xD8]) {
        return None;
    }
    let main = crate::jpeg_segments::segments(jpeg).into_iter().find_map(|(m, s, e)| if m == 0xE1 { jpeg[s + 4..e].strip_prefix(JPEG_XMP) } else { None })?;
    let ext = xmp_ext_packet(&jpeg_xmp_ext(jpeg, main));
    Some(ext.and_then(|e| crate::xmp_ext::with_extended(main, &e)).unwrap_or_else(|| main.to_vec()))
}

/// The extended XMP of a JPEG whose main packet is `xmp`: the segments after their name (GUID,
/// full length, offset, piece), only those of the GUID the main packet names.
pub fn jpeg_xmp_ext(jpeg: &[u8], xmp: &[u8]) -> Vec<Vec<u8>> {
    let Some(guid) = ext_guid(xmp).filter(|_| jpeg.starts_with(&[0xFF, 0xD8])) else { return Vec::new() };
    crate::jpeg_segments::segments(jpeg)
        .into_iter()
        .filter(|&(marker, ..)| marker == 0xE1)
        .filter_map(|(_, s, e)| jpeg[s + 4..e].strip_prefix(JPEG_XMP_EXT))
        .filter(|body| body.len() > 40 && body.starts_with(guid))
        .map(<[u8]>::to_vec)
        .collect()
}

/// The GUID an XMP packet gives for its extended part: 32 hexadecimal digits.
fn ext_guid(xmp: &[u8]) -> Option<&[u8]> {
    let at = xmp.windows(14).position(|w| w == b"HasExtendedXMP")? + 14;
    let start = at + xmp[at..].iter().take(4).position(u8::is_ascii_hexdigit)?;
    xmp.get(start..start + 32).filter(|g| g.iter().all(u8::is_ascii_hexdigit))
}

/// The extended XMP put back together from its segments (`jpeg_xmp_ext`), each piece at its
/// offset; `None` without segments or when they do not make up the full length they declare.
pub fn xmp_ext_packet(segments: &[Vec<u8>]) -> Option<Vec<u8>> {
    let full = u32::from_be_bytes(segments.first()?.get(32..36)?.try_into().ok()?) as usize;
    // At most the pieces there are: a wrong length in a file cannot ask for more memory.
    if full != segments.iter().map(|s| s.len() - 40).sum::<usize>() {
        return None;
    }
    let mut out = vec![0; full];
    for s in segments {
        let offset = u32::from_be_bytes(s[36..40].try_into().ok()?) as usize;
        out.get_mut(offset..offset.checked_add(s.len() - 40)?)?.copy_from_slice(&s[40..]);
    }
    Some(out)
}

/// XMP, Photoshop block (with the IPTC) and colour profile of a file, from what the decoder of
/// `image` gives and, where it gives nothing, from the file itself (TIFF tags, HEIC/AVIF items,
/// PSD resources).
#[derive(Default)]
pub struct Extra {
    pub xmp: Option<Vec<u8>>,
    pub irb: Option<Vec<u8>>,
    pub icc: Option<Vec<u8>>,
    /// EXIF, only where `image` cannot find it (PSD).
    pub exif: Option<Vec<u8>>,
}

pub fn read(bytes: &[u8], d: Option<&mut dyn image::ImageDecoder>) -> Extra {
    let mut x = Extra::default();
    if let Some(d) = d {
        x.xmp = d.xmp_metadata().ok().flatten();
        // JPEG: the Photoshop block; PNG: the text of the raw profile.
        x.irb = d.iptc_metadata().ok().flatten().and_then(|i| as_irb(from_raw_profile(&i).unwrap_or(i)));
    }
    if bytes.starts_with(b"II*\0") || bytes.starts_with(b"MM\0*") {
        // `image` refuses the XMP and the colour profile of small TIFFs (its memory limit follows
        // the image size, TD14).
        if x.xmp.is_none() {
            x.xmp = tiff_tag(bytes, tiff::tags::Tag::Unknown(700));
        }
        x.icc = tiff_tag(bytes, tiff::tags::Tag::IccProfile);
        x.irb = x.irb.or_else(|| tiff_irb(bytes));
    }
    if let Some(p) = crate::psd::metadata(bytes) {
        (x.xmp, x.irb, x.icc, x.exif) = (p.xmp, p.irb, p.icc, p.exif);
    }
    if x.icc.is_none() {
        x.icc = xcf_icc(bytes);
    }
    #[cfg(feature = "heif")]
    if x.xmp.is_none() && bytes.get(4..8) == Some(b"ftyp") {
        (x.xmp, x.icc) = heif(bytes);
    }
    // JPEG XL, which `image` does not read (#213).
    if bytes.starts_with(b"\0\0\0\x0CJXL ") || bytes.starts_with(&[0xFF, 0x0A]) {
        (x.exif, x.xmp, x.icc) = (crate::meta::jxl_exif(bytes), crate::meta::jxl_xmp(bytes), jxl_icc(bytes));
    }
    x
}

/// The colour profile of a JPEG XL's pixels as jxl-oxide decodes them: the file's own, or one
/// made from the colour space it names (Display P3, Rec. 2100…). None for plain sRGB pixels, as
/// for a picture without a profile, and for CMYK, which is decoded to sRGB. Only the codestream's
/// header is read.
fn jxl_icc(bytes: &[u8]) -> Option<Vec<u8>> {
    use jxl_oxide::{InitializeResult, JxlImage};
    const SRGB_CICP: [u8; 4] = [1, 13, 0, 1];
    let mut uninit = JxlImage::builder().build_uninit();
    let (mut at, mut end) = (0, 0);
    let image = loop {
        end = (end + 4096).min(bytes.len());
        let used = uninit.feed_bytes(&bytes[at..end]).ok()?;
        at += used;
        match uninit.try_init().ok()? {
            InitializeResult::Initialized(image) => break image,
            InitializeResult::NeedMoreData(u) => uninit = u,
        }
        if end == bytes.len() && used == 0 {
            return None;
        }
    };
    (!image.pixel_format().has_black() && image.rendered_cicp() != Some(SRGB_CICP)).then(|| image.rendered_icc())
}

/// The colour profile of a GIMP file (XCF), kept by GIMP as the "icc-profile" parasite among the
/// image's properties; only for an RGB image (ImageMagick hands its pixels over unconverted). Its
/// EXIF, XMP and IPTC are left out: GIMP keeps them as text of its own, tag by tag.
fn xcf_icc(bytes: &[u8]) -> Option<Vec<u8>> {
    let u32_at = |i: usize| Some(u32::from_be_bytes(bytes.get(i..i + 4)?.try_into().ok()?) as usize);
    // "gimp xcf " and the version ("file" or "v011"), NUL; width, height, base type (0 = RGB);
    // from version 4 the precision.
    let version = bytes.strip_prefix(b"gimp xcf ")?.get(..4)?;
    let mut i = 14 + 8;
    if u32_at(i)? != 0 {
        return None;
    }
    i += 4;
    if version != b"file" && std::str::from_utf8(&version[1..]).ok()?.parse::<u32>().ok()? >= 4 {
        i += 4;
    }
    // Properties (type, length, data) up to PROP_END (0); PROP_PARASITES is 21: each parasite a
    // name (length with its NUL, text), flags, size and data.
    loop {
        let (kind, len) = (u32_at(i)?, u32_at(i + 4)?);
        let data = bytes.get(i + 8..i + 8 + len)?;
        match kind {
            0 => return None,
            21 => {
                let mut j = 0;
                while j + 4 <= data.len() {
                    let n = u32::from_be_bytes(data.get(j..j + 4)?.try_into().ok()?) as usize;
                    let name = data.get(j + 4..j + 4 + n)?;
                    let size = u32::from_be_bytes(data.get(j + 8 + n..j + 12 + n)?.try_into().ok()?) as usize;
                    let value = data.get(j + 12 + n..j + 12 + n + size)?;
                    if name == b"icc-profile\0" {
                        return crate::encode::profile_fits(value, false).then(|| value.to_vec());
                    }
                    j += 12 + n + size;
                }
            }
            _ => {}
        }
        i += 8 + len;
    }
}

/// The bytes of a tag of a TIFF's first directory.
fn tiff_tag(bytes: &[u8], tag: tiff::tags::Tag) -> Option<Vec<u8>> {
    tiff::decoder::Decoder::new(Cursor::new(bytes)).ok()?.get_tag_u8_vec(tag).ok()
}

/// Photoshop block of a TIFF (34377) with its IPTC (33723), which is often only in the tag.
pub(crate) fn tiff_irb(bytes: &[u8]) -> Option<Vec<u8>> {
    use tiff::tags::Tag;
    let mut d = tiff::decoder::Decoder::new(Cursor::new(bytes)).ok()?;
    let irb = d.get_tag_u8_vec(Tag::Unknown(34377)).ok();
    match (irb, tiff_iim(&mut d, bytes)) {
        (Some(irb), Some(iim)) if self::iim(&irb).is_none() => Some([irb, iim].concat()),
        (Some(irb), _) => Some(irb),
        (None, iim) => iim,
    }
}

/// The IPTC tag of a TIFF, as a Photoshop block.
fn tiff_iim(d: &mut tiff::decoder::Decoder<Cursor<&[u8]>>, bytes: &[u8]) -> Option<Vec<u8>> {
    use tiff::tags::Tag;
    // IPTC is often written as LONGs: their bytes, in the file's order.
    let iim = match d.get_tag(Tag::Unknown(33723)).ok()? {
        tiff::decoder::ifd::Value::List(v) => v
            .into_iter()
            .flat_map(|v| match v {
                tiff::decoder::ifd::Value::Unsigned(n) if bytes.starts_with(b"II") => n.to_le_bytes().to_vec(),
                tiff::decoder::ifd::Value::Unsigned(n) => n.to_be_bytes().to_vec(),
                tiff::decoder::ifd::Value::Byte(b) => vec![b],
                _ => Vec::new(),
            })
            .collect(),
        _ => return None,
    };
    as_irb(iim)
}

/// XMP and colour profile of a HEIC or AVIF image.
#[cfg(feature = "heif")]
fn heif(bytes: &[u8]) -> (Option<Vec<u8>>, Option<Vec<u8>>) {
    let Some(h) = libheif_rs::HeifContext::read_from_bytes(bytes).ok().and_then(|c| c.primary_image_handle().ok()) else { return (None, None) };
    let mut ids = [0; 8];
    let n = h.metadata_block_ids(&mut ids, b"mime");
    let xmp = ids[..n].iter().find(|&&id| h.metadata_content_type(id) == Some("application/rdf+xml")).and_then(|&id| h.metadata(id).ok());
    (xmp, h.color_profile_raw().map(|p| p.data))
}

/// Which directory of a TIFF an EXIF field goes in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dir {
    Main,
    Exif,
    Gps,
}

/// The fields of an EXIF block (as `meta::exif_chunk` writes it) for a TIFF written by the `tiff`
/// crate: directory, tag, type and value in this machine's byte order. Left out: the tags of the
/// image data (the encoder writes its own), the directory links (written again) and a maker note
/// whose offsets point into the original file (`meta::movable_maker_note`).
pub fn tiff_fields(exif: &[u8]) -> Vec<(Dir, u16, tiff::tags::Type, Vec<u8>)> {
    use exif::{Context, Tag, Value};
    use tiff::tags::Type;
    // Directories with a "next" link where none is expected (seen in a Lightroom JPEG) are read
    // all the same.
    let mut r = exif::Reader::new();
    r.continue_on_error(true);
    let Ok(e) = r.read_raw(exif.to_vec()).or_else(|e| e.distill_partial_result(|_| {})) else { return Vec::new() };
    e.fields()
        .filter(|f| f.ifd_num == exif::In::PRIMARY)
        .filter_map(|f| {
            let dir = match f.tag.context() {
                Context::Tiff if crate::meta::keep_field(f) => Dir::Main,
                Context::Exif if f.tag != Tag::InteropIFDPointer && (f.tag != Tag::MakerNote || crate::meta::movable_maker_note(f)) => Dir::Exif,
                Context::Gps => Dir::Gps,
                _ => return None,
            };
            let (ty, b): (Type, Vec<u8>) = match &f.value {
                Value::Byte(v) => (Type::BYTE, v.clone()),
                Value::Ascii(v) => (Type::ASCII, v.iter().flat_map(|s| s.iter().copied().chain([0])).collect()),
                Value::Short(v) => (Type::SHORT, v.iter().flat_map(|x| x.to_ne_bytes()).collect()),
                Value::Long(v) => (Type::LONG, v.iter().flat_map(|x| x.to_ne_bytes()).collect()),
                Value::Rational(v) => (Type::RATIONAL, v.iter().flat_map(|x| [x.num, x.denom]).flat_map(u32::to_ne_bytes).collect()),
                Value::SByte(v) => (Type::SBYTE, v.iter().map(|&x| x as u8).collect()),
                Value::Undefined(v, _) => (Type::UNDEFINED, v.clone()),
                Value::SShort(v) => (Type::SSHORT, v.iter().flat_map(|x| x.to_ne_bytes()).collect()),
                Value::SLong(v) => (Type::SLONG, v.iter().flat_map(|x| x.to_ne_bytes()).collect()),
                Value::SRational(v) => (Type::SRATIONAL, v.iter().flat_map(|x| [x.num, x.denom]).flat_map(i32::to_ne_bytes).collect()),
                Value::Float(v) => (Type::FLOAT, v.iter().flat_map(|x| x.to_ne_bytes()).collect()),
                Value::Double(v) => (Type::DOUBLE, v.iter().flat_map(|x| x.to_ne_bytes()).collect()),
                Value::Unknown(..) => return None,
            };
            (!b.is_empty()).then_some((dir, f.tag.number(), ty, b))
        })
        .collect()
}

#[cfg(test)]
pub(crate) mod tests {

    /// Audit N15.d3: a photo turned without loss whose XMP, once made to fit, has no room in its
    /// segment and cannot be split keeps the one it had (ratings, keywords), rather than none.
    #[test]
    fn an_xmp_that_cannot_be_split_stays_as_it_was() {
        use super::{JPEG_XMP, JPEG_XMP_MAX, app1, fit_jpeg_segments};
        let rdf = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";
        // One of the properties that stay in the main packet, long to a few bytes from the most
        // there can be (made up): a size of one digit becomes one of five.
        let packet = |fill: usize| {
            format!(
                "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"{rdf}\"><rdf:Description rdf:about=\"\" xmlns:tiff=\"http://ns.adobe.com/tiff/1.0/\" xmlns:hdrgm=\"http://ns.adobe.com/hdr-gain-map/1.0/\" tiff:ImageWidth=\"1\" tiff:ImageLength=\"1\" hdrgm:MadeUp=\"{}\"/></rdf:RDF></x:xmpmeta>",
                "a".repeat(fill)
            )
        };
        let xmp = packet(JPEG_XMP_MAX - packet(0).len());
        assert_eq!(xmp.len(), JPEG_XMP_MAX);
        let jpeg = [&[0xFF, 0xD8][..], &app1(&[JPEG_XMP, xmp.as_bytes()].concat()), &[0xFF, 0xDA, 0, 2, 0xFF, 0xD9]].concat();
        assert!(crate::xmp::fit(Some(xmp.as_bytes()), 12345, 12345, None).is_some_and(|x| x.len() > JPEG_XMP_MAX), "it does not fit any more");
        let out = fit_jpeg_segments(&jpeg, 12345, 12345, false);
        assert!(super::jpeg_xmp_whole(&out).as_deref() == Some(xmp.as_bytes()), "the XMP went");
    }

    /// In a TIFF the IPTC is padded to 4 bytes, in the Photoshop block too, and a current digest
    /// stays current; one already out of date is left as it was.
    #[test]
    fn tiff_iptc_padded() {
        use super::{IPTC, IPTC_DIGEST, iim, resource, resources, tiff_iptc};
        let old = [0x1C, 2, 80, 0, 4, b'A', b'n', b'n', b'a'];
        let digest = |irb: &[u8]| resources(irb).into_iter().find(|(id, _)| *id == IPTC_DIGEST).and_then(|(_, r)| super::data(r).map(<[u8]>::to_vec));
        let (padded, block) = tiff_iptc(&[resource(IPTC, &old), resource(IPTC_DIGEST, &md5::compute(old).0)].concat()).unwrap();
        assert_eq!(padded, [&old[..], &[0, 0, 0]].concat());
        assert_eq!(iim(&block), Some(&padded[..]));
        assert_eq!(digest(&block), Some(md5::compute(&padded).0.to_vec()));
        let (_, block) = tiff_iptc(&[resource(IPTC, &old), resource(IPTC_DIGEST, &[9; 16])].concat()).unwrap();
        assert_eq!(digest(&block), Some(vec![9; 16]));
        assert!(tiff_iptc(&resource(1036, &[1; 4])).is_none());
    }

    /// IPTCDUE: a Photoshop block with two IPTC, written in a TIFF with everything kept, has both, each
    /// padded; the tag has the first, which programs read, and the digest is of that one.
    #[test]
    fn tiff_keeps_every_iptc_of_a_block() {
        use crate::encode::{Format, Options, Original};
        // Made up, of a length that needs padding and of one that does not.
        let (first, second) = (crate::xmp::tests::iim(&[(80, "Anna")]), crate::xmp::tests::iim(&[(80, "Bob")]));
        let irb = [resource(IPTC, &first), resource(IPTC_DIGEST, &md5::compute(&first).0), resource(IPTC, &second), resource(1034, &[1])].concat();
        let padded = [&first[..], &[0; 3]].concat();
        let whole = [resource(IPTC, &padded), resource(IPTC_DIGEST, &md5::compute(&padded).0), resource(IPTC, &second), resource(1034, &[1])].concat();
        assert_eq!(tiff_iptc(&irb), Some((padded, whole.clone())));
        // From a JPEG with that block to a TIFF, and from that TIFF to another.
        let image = image::DynamicImage::new_rgb8(2, 2);
        let mut jpeg = Vec::new();
        image.write_to(&mut Cursor::new(&mut jpeg), image::ImageFormat::Jpeg).unwrap();
        let body = [JPEG_PHOTOSHOP, &irb].concat();
        let mut file = [&jpeg[..2], &[0xFF, 0xED], &((body.len() + 2) as u16).to_be_bytes(), &body, &jpeg[2..]].concat();
        for from in ["a.jpg", "a.tif"] {
            file = Original::with_meta_of(image.clone(), &file, from).encode(&Options { format: Format::Tiff, ..Options::default() }).unwrap();
            assert_eq!(tiff_irb(&file).as_ref(), Some(&whole), "from {from}");
        }
    }

    /// exiftool writes the digest of a TIFF's IPTC before padding it (#48): the IIM read from the
    /// tag carries the padding, the digest is that of the IIM without it, and it is current.
    #[test]
    fn tiff_iptc_exiftool_digest() {
        use super::{IPTC, IPTC_DIGEST, resource, resources, tiff_iptc};
        let old = [0x1C, 2, 80, 0, 4, b'A', b'n', b'n', b'a'];
        let tag = [&old[..], &[0, 0, 0]].concat();
        let digest = |irb: &[u8]| resources(irb).into_iter().find(|(id, _)| *id == IPTC_DIGEST).and_then(|(_, r)| super::data(r).map(<[u8]>::to_vec));
        let (padded, block) = tiff_iptc(&[resource(IPTC_DIGEST, &md5::compute(old).0), resource(IPTC, &tag)].concat()).unwrap();
        assert_eq!(padded, tag);
        assert_eq!(digest(&block), Some(md5::compute(&tag).0.to_vec()));
        // Only zeros are padding: the digest of an IIM missing a byte that is not zero stays.
        let full = [&old[..], &[7, 7, 7]].concat();
        let (_, block) = tiff_iptc(&[resource(IPTC_DIGEST, &md5::compute(&full[..11]).0), resource(IPTC, &full)].concat()).unwrap();
        assert_eq!(digest(&block), Some(md5::compute(&full[..11]).0.to_vec()));
    }

    /// An XCF by hand: header, the parasites property with an "icc-profile", PROP_END.
    #[test]
    fn xcf_profile() {
        let xcf = |base: u32, icc: &[u8]| {
            let mut p = Vec::new();
            for (name, data) in [(&b"gimp-comment\0"[..], &b"hi"[..]), (b"icc-profile\0", icc)] {
                p.extend((name.len() as u32).to_be_bytes());
                p.extend(name);
                p.extend(1u32.to_be_bytes());
                p.extend((data.len() as u32).to_be_bytes());
                p.extend(data);
            }
            let mut f = b"gimp xcf v011\0".to_vec();
            for v in [64u32, 48, base, 150] {
                f.extend(v.to_be_bytes());
            }
            f.extend(21u32.to_be_bytes());
            f.extend((p.len() as u32).to_be_bytes());
            f.extend(p);
            f.extend([0; 8]);
            f
        };
        let rgb = [&[0u8; 16][..], b"RGB ", &[0; 20]].concat();
        assert_eq!(super::xcf_icc(&xcf(0, &rgb)), Some(rgb.clone()));
        // A grey image, or a profile not for RGB: the pixels go out as RGB, so none.
        assert_eq!(super::xcf_icc(&xcf(1, &rgb)), None);
        assert_eq!(super::xcf_icc(&xcf(0, &[&[0u8; 16][..], b"GRAY", &[0; 20]].concat())), None);
        assert_eq!(super::xcf_icc(b"not a GIMP file"), None);
    }

    use super::*;

    /// Thumbnails and slices out, the rest of the Photoshop block (IPTC and its digest) as it was;
    /// IPTC found again from the block, and from a raw profile as exiftool writes it in PNG.
    #[test]
    fn photoshop_block() {
        let iim = crate::xmp::tests::iim(&[(80, "Ann")]);
        let irb = [resource(1033, &[1, 2, 3]), resource(IPTC, &iim), resource(1050, b"slices"), resource(1061, &[9; 16]), resource(1036, &[4; 5])].concat();
        let fitted = fit_irb(&irb).unwrap();
        assert_eq!(fitted, [resource(IPTC, &iim), resource(1061, &[9; 16])].concat());
        assert_eq!(super::iim(&fitted), Some(iim.as_slice()));
        assert_eq!(fit_irb(&resource(1036, &[1])), None);
        assert_eq!(as_irb(iim.clone()), Some(irb_of_iim(&iim)));
        assert_eq!(as_irb([JPEG_PHOTOSHOP, &fitted].concat()), Some(fitted.clone()));
        let text = raw_profile("IPTC profile", &fitted);
        assert!(text.starts_with("\nIPTC profile\n      "));
        assert_eq!(from_raw_profile(text.as_bytes()), Some(fitted));
    }

    /// A JPEG turned without loss keeps XMP and IPTC, made to fit: sizes, no Camera Raw, no thumbnail.
    #[test]
    fn lossless_turn() {
        let mut jpeg = Vec::new();
        image::DynamicImage::ImageRgb8(image::RgbImage::new(32, 16)).write_to(&mut Cursor::new(&mut jpeg), image::ImageFormat::Jpeg).unwrap();
        let iim = crate::xmp::tests::iim(&[(80, "Ann")]);
        let irb = [resource(1036, &[1; 9]), irb_of_iim(&iim)].concat();
        let seg = |m: u8, parts: &[&[u8]]| [&[0xFF, m][..], &((parts.iter().map(|p| p.len()).sum::<usize>() + 2) as u16).to_be_bytes(), &parts.concat()].concat();
        let file = [&jpeg[..2], &seg(0xE1, &[JPEG_XMP, crate::xmp::tests::SAMPLE.as_bytes()]), &seg(0xED, &[JPEG_PHOTOSHOP, &irb]), &jpeg[2..]].concat();
        let (out, lossy) = crate::save_back::turned_file(&file, "a.jpg", crate::transform::Turn::default().then(crate::transform::Op::Cw)).unwrap();
        assert!(!lossy);
        crate::encode::tests::kept_xmp_like(&out, 16, 32);
        let x = read(&out, Some(&mut image::codecs::jpeg::JpegDecoder::new(Cursor::new(&out)).unwrap()));
        assert_eq!(x.irb, Some(irb_of_iim(&iim)));
    }

    /// An XMP that fills its segment grows when made to fit a lossless turn (Camera Raw settings
    /// marked as applied): it is split as in every JPEG written, not left out (#217).
    #[test]
    fn lossless_turn_with_a_full_xmp() {
        let mut jpeg = Vec::new();
        image::DynamicImage::ImageRgb8(image::RgbImage::new(32, 16)).write_to(&mut Cursor::new(&mut jpeg), image::ImageFormat::Jpeg).unwrap();
        // Without the thumbnail, which would make room when it goes.
        let sample = crate::xmp::tests::SAMPLE;
        let (t0, t1) = (sample.find("<xmp:Thumbnails>").unwrap(), sample.find("</xmp:Thumbnails>").unwrap() + "</xmp:Thumbnails>".len());
        let sample = format!("{}{}", &sample[..t0], &sample[t1..]);
        let at = sample.find("</rdf:Description>").unwrap();
        let long = |n: usize| format!("{}<dc:source>{}</dc:source>{}", &sample[..at], "s".repeat(n), &sample[at..]);
        let xmp = long(JPEG_XMP_MAX - long(0).len() - 4);
        let body = [JPEG_XMP, xmp.as_bytes()].concat();
        assert!(body.len() <= 65533);
        assert!(crate::xmp::fit(Some(xmp.as_bytes()), 16, 32, None).unwrap().len() > JPEG_XMP_MAX, "made to fit, it no longer fits its segment");
        let file = [&jpeg[..2], &[0xFF, 0xE1], &((body.len() + 2) as u16).to_be_bytes(), &body, &jpeg[2..]].concat();
        assert!(crate::xmp::fit(Some(xmp.as_bytes()), 16, 32, None).unwrap().len() > JPEG_XMP_MAX, "made to fit, it no longer fits its segment");
        let (out, lossy) = crate::save_back::turned_file(&file, "a.jpg", crate::transform::Turn::default().then(crate::transform::Op::Cw)).unwrap();
        assert!(!lossy);
        let back = String::from_utf8(jpeg_xmp_whole(&out).expect("the XMP is lost")).unwrap();
        assert!(back.contains("crs:AlreadyApplied=\"True\"") && back.contains(&"s".repeat(1000)), "{back}");
    }

    /// XMP and IPTC put in a PNG are read back by `image`, the PNG still decodes.
    #[test]
    fn png_with_xmp_and_iptc() {
        use image::ImageDecoder;
        let mut png = Vec::new();
        image::DynamicImage::ImageRgb8(image::RgbImage::new(4, 3)).write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let irb = irb_of_iim(&crate::xmp::tests::iim(&[(116, "© Ann")]));
        let out = png_chunks(png, Some(b"<x:xmpmeta/>"), Some(&irb));
        let mut d = image::codecs::png::PngDecoder::new(Cursor::new(&out)).unwrap();
        assert_eq!(d.xmp_metadata().unwrap().unwrap(), b"<x:xmpmeta/>");
        let x = read(&out, Some(&mut d));
        assert_eq!(x.irb, Some(irb));
        assert_eq!(crate::decode::decode_full(&out, "x.png").unwrap().width(), 4);
    }

    /// The bytes "IDAT" inside a chunk before the image data (a text, an EXIF, a profile) are
    /// not the image data: XMP and IPTC go before the real one, the PNG stays whole (#219).
    #[test]
    fn png_chunks_walked_not_searched() {
        use image::ImageDecoder;
        let mut png = Vec::new();
        image::DynamicImage::ImageRgb8(image::RgbImage::new(4, 3)).write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let at = png.windows(4).position(|w| w == b"IDAT").unwrap() - 4;
        let mut text = Vec::new();
        chunk(&mut text, b"tEXt", b"Comment\0an IDAT in the words");
        png.splice(at..at, text);
        let irb = irb_of_iim(&crate::xmp::tests::iim(&[(116, "© Ann")]));
        let out = png_chunks(png, Some(b"<x:xmpmeta/>"), Some(&irb));
        let mut d = image::codecs::png::PngDecoder::new(Cursor::new(&out)).unwrap();
        assert_eq!(d.xmp_metadata().unwrap().as_deref(), Some(&b"<x:xmpmeta/>"[..]));
        assert_eq!(read(&out, Some(&mut d)).irb, Some(irb));
        assert_eq!(crate::decode::decode_full(&out, "x.png").unwrap().width(), 4);
    }

    /// Calls `read` on `sample` damaged as a file can be: cut at every length, each byte set to
    /// 0 and to 0xFF, each two bytes set to 0 (a length of nothing). A panic, or a call that has
    /// not ended after 10 s (a loop that never ends), says the damage that made it (audit 3.18).
    pub(crate) fn never_panics(sample: &[u8], read: impl Fn(&[u8]) + Send + Sync + 'static) {
        let read = std::sync::Arc::new(read);
        let set = |at: usize, to: &[u8]| {
            let mut b = sample.to_vec();
            let end = (at + to.len()).min(b.len());
            b[at..end].copy_from_slice(&to[..end - at]);
            b
        };
        let tries = |b: Vec<u8>, how: String| {
            let (done, ended) = std::sync::mpsc::channel();
            let read = read.clone();
            std::thread::spawn(move || {
                read(&b);
                let _ = done.send(());
            });
            match ended.recv_timeout(std::time::Duration::from_secs(10)) {
                Ok(()) => {}
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => panic!("{how}: a panic"),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => panic!("{how}: not ended after 10 s"),
            }
        };
        for n in 0..sample.len() {
            tries(sample[..n].to_vec(), format!("cut at {n}"));
        }
        for at in 0..sample.len() {
            tries(set(at, &[0]), format!("byte {at} set to 0"));
            tries(set(at, &[0xFF]), format!("byte {at} set to 0xFF"));
            tries(set(at, &[0, 0]), format!("bytes {at} and the next set to 0"));
        }
    }

    /// A small JPEG with an extended XMP: its main packet in one segment, the extended part in
    /// two, as `jpeg_xmp_segments` writes a large one.
    fn jpeg_with_extended_xmp() -> Vec<u8> {
        let mut jpeg = Vec::new();
        image::DynamicImage::ImageRgb8(image::RgbImage::new(8, 8)).write_to(&mut Cursor::new(&mut jpeg), image::ImageFormat::Jpeg).unwrap();
        let xmp = crate::xmp_fields::tests::LIGHTROOM.replace("Faro", "Faro è");
        let (main, ext) = crate::xmp_ext::split(xmp.as_bytes(), xmp.len() * 3 / 4).unwrap();
        let guid = ext_guid(&main).unwrap().to_vec();
        let half = ext.len() / 2;
        let piece = |at: usize, to: usize| [JPEG_XMP_EXT, &guid, &(ext.len() as u32).to_be_bytes(), &(at as u32).to_be_bytes(), &ext[at..to]].concat();
        let segment = |body: &[u8]| [&[0xFF, 0xE1][..], &((body.len() + 2) as u16).to_be_bytes(), body].concat();
        let inside = [segment(&[JPEG_XMP, &main].concat()), segment(&piece(0, half)), segment(&piece(half, ext.len()))].concat();
        let file = [&jpeg[..2], &inside, &jpeg[2..]].concat();
        assert!(jpeg_xmp_whole(&file).unwrap().len() > main.len(), "the extended part is read");
        file
    }

    /// Damaged JPEGs (audit 3.18): what reads their XMP, Photoshop block and gain map, and the
    /// metadata panel, give what they can and never panic.
    #[test]
    fn damaged_jpegs_never_panic() {
        for sample in [crate::ultrahdr::tests::sample(16, 8), jpeg_with_extended_xmp()] {
            never_panics(&sample, |b| {
                crate::ultrahdr::is(b);
                jpeg_xmp_whole(b);
                crate::mwg::photoshop_block(b);
                crate::meta::read_file_with(b, "a.jpg", None);
            });
        }
    }

    /// Damaged TIFFs (audit 3.18): their XMP, Photoshop block and IPTC never panic.
    #[test]
    fn damaged_tiffs_never_panic() {
        use crate::encode::{Format, Options, Original};
        let photo = Original::with_meta(image::DynamicImage::new_rgb8(2, 2), &crate::ultrahdr::tests::sample(16, 8));
        let tiff = photo.encode(&Options { format: Format::Tiff, ..Default::default() }).unwrap();
        assert!(crate::mwg::photoshop_block(&tiff).as_deref().and_then(iim).is_some(), "a TIFF with its IPTC");
        never_panics(&tiff, |b| {
            read(b, None);
            crate::mwg::photoshop_block(b);
        });
    }

    /// Manual, `cargo test --release meta_live -- --ignored --nocapture`: every image in
    /// `EYECANSEE_META` through each save path, written to `EYECANSEE_META_OUT` as
    /// `<name>.<path>.<ext>`: crop (Rotate and crop), turn (Save), and conversion at half size to
    /// JPEG, PNG, WebP, TIFF and AVIF (Convert and resize, Save in another format). The tags lost
    /// are counted with exiftool.
    #[test]
    #[ignore = "files of your own and exiftool: EYECANSEE_META"]
    fn meta_live() {
        use crate::encode::{Format, Options, Original};
        let (src, dst) = (std::env::var("EYECANSEE_META").unwrap(), std::env::var("EYECANSEE_META_OUT").unwrap());
        let dst = std::path::Path::new(&dst);
        for e in std::fs::read_dir(src).unwrap() {
            let path = e.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().to_string();
            let ext = name.rsplit_once('.').unwrap().1.to_string();
            let bytes = std::fs::read(&path).unwrap();
            let out = |what: &str, ext: &str, r: Result<Vec<u8>, String>| match r {
                Ok(b) => std::fs::write(dst.join(format!("{name}.{what}.{ext}")), b).unwrap(),
                Err(e) => println!("{name} {what}: ERROR {e}"),
            };
            let img = crate::decode::decode_full(&bytes, &name).unwrap();
            let (w, h) = (img.width(), img.height());
            out("crop", &ext, crate::save_back::encoded_back(&bytes, &name, img.crop_imm(w / 10, h / 10, w * 7 / 10, h * 7 / 10)).map(|r| r.0));
            out("turn", &ext, crate::save_back::turned_file(&bytes, &name, crate::transform::Turn::default().then(crate::transform::Op::Cw)).map(|r| r.0));
            let half = Original::with_meta_of(img.resize(w / 2, h / 2, image::imageops::FilterType::Triangle), &bytes, &name);
            for f in [Format::Jpeg, Format::Png, Format::Webp, Format::Tiff, Format::Avif] {
                out("to", f.ext(), half.encode(&Options { format: f, ..Default::default() }));
            }
        }
    }
}
