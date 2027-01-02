//! Ultra HDR JPEGs (Android 14 and later, most phone photos): the photo, then a second JPEG, the
//! gain map, after its end. The MPF segment of the photo says where the gain map starts and how
//! long it is, the XMP container directory says its length again. Turned as a whole: both
//! pictures the same way, then lengths and offsets written again, so the photo stays HDR. The
//! same for Rotate and crop (`edited`), the gain map edited at its own scale. A Motion Photo
//! without a gain map is turned whole too: the photo, and its video shown turned (`motion_turned`).

use image::DynamicImage;

use crate::binary::{find, u16_at, u32_at};
use crate::encode::{Format, Options, Original};
use crate::jpeg_segments::segments;
use crate::rotate::{Crop, Edit};
use crate::transform::{self, Turn};

/// How the APP2 segment with the gain map's data of ISO 21496-1 begins, in the photo and in the gain map.
const ISO_GAIN_MAP: &[u8] = b"urn:iso:std:iso:ts:21496:-1\0";

/// Where the parts of an Ultra HDR file are: the gain map from `gain` to `end`; after it zeros
/// (padding) or, in a Motion Photo, its video (`video`).
struct Parts {
    gain: usize,
    end: usize,
    video: bool,
}

/// The two pictures of an Ultra HDR file, if it is one: an MPF segment listing exactly two
/// images (its table in it), the second starting where the photo ends and followed only by padding or by the video
/// of a Motion Photo (an MP4 or MOV: its first box is `ftyp`; Pixel and Xiaomi, #54).
fn parts(b: &[u8]) -> Option<Parts> {
    let m = mpf(b)?;
    if m.images != 2 || !m.inside {
        return None;
    }
    let size = u32_at(b, m.table + 16 + 4, m.little)? as usize;
    let gain = m.tiff + u32_at(b, m.table + 16 + 8, m.little)? as usize;
    let end = gain.checked_add(size)?;
    let jpeg = b.get(gain..end)?;
    // Anything but padding between the two (a maker's data, a video) would go with a turn.
    if crate::save_back::jpeg_end(b).is_some_and(|(photo, _)| b.get(photo..gain).is_some_and(|between| between.iter().any(|&x| x != 0))) {
        return None;
    }
    let video = b.get(end + 4..end + 8) == Some(b"ftyp");
    (jpeg.starts_with(&[0xFF, 0xD8, 0xFF]) && (video || b[end..].iter().all(|&x| x == 0))).then_some(Parts { gain, end, video })
}

/// Is this an Ultra HDR JPEG (with a Motion Photo video after it or not) that `turned` can turn?
pub fn is(b: &[u8]) -> bool {
    parts(b).is_some()
}

/// Can `turned` turn this phone photo keeping all of it: an Ultra HDR JPEG, or a Motion Photo
/// without a gain map? (`save_back::can_turn_in_place` refuses both: a plain turn would lose
/// what comes after the photo.)
pub fn turns_whole(b: &[u8]) -> bool {
    is(b) || motion_parts(b).is_some()
}

/// The file carries a video after its picture (a Motion Photo, a MicroVideo): an MP4 or MOV
/// (`ftyp` box) where its XMP or Samsung's trailer says, after the gain map of an Ultra HDR photo,
/// or after the end of a photo without MPF. An edit that is more than a turn writes the photo
/// alone: the editor's confirmation says the video goes (#201).
pub fn has_video(b: &[u8]) -> bool {
    crate::motion::video_start(b).is_some() || parts(b).is_some_and(|p| p.video) || motion_parts(b).is_some()
}

/// The MPF segment lists pictures that are not the photo's previews: a depth map, the other
/// shots of a stereo or multi-angle photo, a gain map. Types of the MP entries (CIPA DC-007):
/// 0x030000 the primary picture, 0x010001 and 0x010002 large thumbnails (the previews cameras
/// add, which every save leaves out); the others are pictures of their own.
pub fn other_pictures(b: &[u8]) -> bool {
    let Some(m) = mpf(b) else { return false };
    (0..m.images).any(|k| u32_at(b, m.table + 16 * k, m.little).is_some_and(|attr| !matches!(attr & 0x00FF_FFFF, 0x03_0000 | 0x01_0001 | 0x01_0002)))
}

/// A Motion Photo without a gain map (Pixel and Samsung phones, the "MVIMG" files): the photo,
/// then after its end the video (an MP4 or MOV: a `ftyp` box, and a video track that
/// `mp4::turned` can turn), maybe with the maker's data around it (Samsung). Where the photo
/// ends and where the video starts. Not with an MPF segment: the pictures it lists after the
/// photo would move.
fn motion_parts(b: &[u8]) -> Option<(usize, usize)> {
    let (end, mpf) = crate::save_back::jpeg_end(b)?;
    if mpf {
        return None;
    }
    let video = end + b.get(end..)?.windows(8).position(|w| &w[4..] == b"ftyp")?;
    crate::mp4::turned(&b[video..], Turn::default())?;
    Some((end, video))
}

/// A Motion Photo without a gain map turned: the photo as `one` turns it, with the XMP that
/// describes the video, then all that followed it as it was, the video shown turned the same
/// way (its display matrix changed, nothing encoded again). The lengths and offsets the XMP and
/// the maker's data give count from the end of the file, which does not change.
fn motion_turned(b: &[u8], turn: Turn, sidecar: Option<&[u8]>) -> Option<Result<(Vec<u8>, bool), String>> {
    let (end, video) = motion_parts(b)?;
    let photo = &b[..end];
    Some((|| {
        let turned_video = crate::mp4::turned(&b[video..], turn).ok_or("Motion Photo: its video could not be turned")?;
        let (mut out, lossy) = one(photo, turn, |j| transform::jpeg_lossless(j, turn))?;
        keep_video_xmp(&mut out, photo)?;
        let mut out = beside(out, sidecar);
        out.extend_from_slice(&b[end..video]);
        out.extend(turned_video);
        Ok((out, lossy))
    })())
}

/// The file turned, photo and gain map, and the video of a Motion Photo after them shown turned
/// the same way (nothing is lost, #54); a Motion Photo without a gain map as `motion_turned`
/// does it; `None` if it is neither (`turns_whole`).
/// Also says whether it lost quality (a picture whose size is not a multiple of the JPEG blocks
/// is encoded again at quality 95).
/// `sidecar`: the XMP of the photo's sidecar (#24), joined to the photo's own for a copy
/// (`meta_write::jpeg_with_sidecar`); the description of the gain map and of the video stays the
/// file's.
pub fn turned(b: &[u8], turn: Turn, sidecar: Option<&[u8]>) -> Option<Result<(Vec<u8>, bool), String>> {
    let Some(p) = parts(b) else { return motion_turned(b, turn, sidecar) };
    let (photo, gain) = split(b)?;
    Some((|| {
        // The gain map has the photo's pixels in the photo's orientation: it turns as they do.
        let total = turn.after(transform::exif_turn(photo));
        let (mut new_photo, lossy_photo) = one(photo, turn, |j| transform::jpeg_lossless(j, turn))?;
        let (gain, lossy_gain) = one(gain, total, |j| transform::jpeg_lossless_total(j, total))?;
        if p.video {
            keep_video_xmp(&mut new_photo, photo)?;
        }
        let mut out = assemble(beside(new_photo, sidecar), &gain)?;
        if p.video {
            out.extend(crate::mp4::turned(&b[p.end..], turn).ok_or("Motion Photo: its video could not be turned")?);
        }
        Ok((out, lossy_photo || lossy_gain))
    })())
}

/// The picture `photo` with the XMP of the `sidecar`, if there is one, joined to its own.
fn beside(photo: Vec<u8>, sidecar: Option<&[u8]>) -> Vec<u8> {
    match sidecar {
        Some(side) => crate::meta_write::jpeg_with_sidecar(photo, side),
        None => photo,
    }
}

/// The XMP of the turned `photo` made again from the original's `old`, keeping the description
/// of the video that is written after the gain map (`xmp::fit_keeping_video`).
fn keep_video_xmp(photo: &mut Vec<u8>, old: &[u8]) -> Result<(), String> {
    let xmp = |b: &[u8]| segments(b).into_iter().find(|&(m, s, e)| m == 0xE1 && b[s + 4..e].starts_with(crate::meta_write::JPEG_XMP));
    // Without an XMP of its own (older Samsung phones) the video is described only by the maker's data.
    let Some((_, os, oe)) = xmp(old) else { return Ok(()) };
    let Some((_, s, e)) = xmp(photo) else { return Err("Motion Photo: XMP lost".into()) };
    let (w, h) = image::ImageReader::new(std::io::Cursor::new(&photo[..])).with_guessed_format().map_err(|e| e.to_string())?.into_dimensions().map_err(|e| e.to_string())?;
    let packet = crate::xmp::fit_keeping_video(&old[os + 4 + crate::meta_write::JPEG_XMP.len()..oe], w, h);
    let body = [crate::meta_write::JPEG_XMP, &packet].concat();
    let len = u16::try_from(body.len() + 2).map_err(|_| "Motion Photo: XMP too long")?;
    photo.splice(s..e, [&[0xFF, 0xE1][..], &len.to_be_bytes(), &body].concat());
    Ok(())
}

/// The photo after "Rotate and crop" (`image`: decoded upright and already edited) written back
/// as Ultra HDR: the gain map gets the same edits, scaled to its size, so the photo stays HDR.
/// `holes` (left, top, right, bottom in pixels of the edited photo: the editor's cover boxes and
/// opaque objects) get the lowest gain on every pixel of the gain map they touch even in part, and
/// on those next to them mixed with what was there.
/// `size`: the photo resized in the editor (#114) to this size, upright, before the edits: the
/// gain map is resized as Convert and resize does it (`resized`). `from`: the sidecar, and whether
/// the editor changed the picture, as `rebuilt` takes them.
pub fn edited(b: &[u8], image: DynamicImage, edits: &[Edit], holes: &[[f32; 4]], size: Option<(u32, u32)>, meta: crate::meta_strip::Keep, from: (Option<&[u8]>, bool)) -> Result<Vec<u8>, String> {
    let (photo, _) = split(b).ok_or("not Ultra HDR")?;
    // At its own quality and subsampling: not compressed harder a second time.
    let o = crate::encode::jpeg_quality::like(photo, Options { format: Format::Jpeg, meta, ..Options::default() });
    edited_with(b, image, edits, holes, &o, size, from)
}

/// As `edited`, the photo encoded with `o` (Save in another format, #66).
fn edited_with(b: &[u8], image: DynamicImage, edits: &[Edit], holes: &[[f32; 4]], o: &Options, size: Option<(u32, u32)>, from: (Option<&[u8]>, bool)) -> Result<Vec<u8>, String> {
    let (photo, gain) = split(b).ok_or("not Ultra HDR")?;
    // The gain map upright as the photo shown, then the edits at its scale.
    let turn = transform::exif_turn(photo);
    let (w, h) = image::ImageReader::new(std::io::Cursor::new(photo)).with_guessed_format().map_err(|e| e.to_string())?.into_dimensions().map_err(|e| e.to_string())?;
    let mut g = crate::decode::decode_full(gain, "x.jpg")?;
    let gray = !g.color().has_color();
    turn.apply(&mut g);
    // Long side to long side: the same whatever the orientation.
    let mut k = g.width().max(g.height()) as f32 / w.max(h) as f32;
    // How far from a hole a pixel of the gain map can still have something of what is in it.
    let mut edge = 0.0f32;
    if let Some((w, h)) = size {
        // Its share of the photo kept, smooth as in `resized`.
        let old = g.width();
        let (gw, gh) = gain_size((old, g.height()), (w, h), k)?;
        g = g.resize_exact(gw, gh, image::imageops::FilterType::Triangle);
        edge += (g.width() as f32 / old as f32).max(1.0);
        k = g.width().max(g.height()) as f32 / w.max(h) as f32;
    }
    let (mut part, mut left) = (false, size.unwrap_or(if turn.sideways() { (h, w) } else { (w, h) }));
    for e in edits {
        part |= e.turn.upside_down() || e.cuts(left);
        left = e.crop.pixels();
        let crop = Crop { cx: e.crop.cx * k, cy: e.crop.cy * k, w: e.crop.w * k, h: e.crop.h * k };
        // Of another shape than its photo, it would grow.
        crate::pixel_limit::check(crop.w as u64, crop.h as u64)?;
        // ponytail: corners outside the photo take the lowest gain (0), no boost when GainMapMin
        // is 0 as on the phones seen; read hdrgm:GainMapMin if a photo has another one.
        let whole = if e.turn.sideways() { (g.height(), g.width()) } else { (g.width(), g.height()) };
        Edit { crop, fill: Some([0; 3]), ..*e }.apply(&mut g);
        // Its pixels no longer lie on whole pixels of the photo: one for the rounding of the crop,
        // one mixed with its neighbours by the angle.
        if e.angle != 0.0 || (e.crop.cx, e.crop.cy) != (0.0, 0.0) || (g.width(), g.height()) != whole {
            edge += 2.0;
        }
    }
    let (kx, ky) = (g.width() as f32 / image.width() as f32, g.height() as f32 / image.height() as f32);
    let holes: Vec<_> = holes.iter().map(|&[l, t, r, b]| [l - edge / kx, t - edge / ky, r + edge / kx, b + edge / ky]).collect();
    lowest_gain(&mut g, &holes, kx, ky);
    rebuilt(photo, image, o, gain, g, gray, (from.0, from.1, part))
}

/// The photo after Convert and resize (`image`: decoded upright, turned by `turn`, maybe cut to
/// `cut` (left, top, width, height of the turned photo) and resized) written as JPEG with `o`
/// and still Ultra HDR (#65): the gain map turned and cut the same way and resized by the same
/// factor (bilinear: a smooth picture, no halos), at its own quality. The video of a Motion Photo
/// is not written: the copy is a new, smaller file. Cut, no picture of the whole original goes with
/// it (`Original::edited`). `sidecar` as `rebuilt` takes it.
pub fn resized(b: &[u8], image: DynamicImage, turn: Turn, cut: Option<(u32, u32, u32, u32)>, o: &Options, sidecar: Option<&[u8]>) -> Result<Vec<u8>, String> {
    let (photo, gain) = split(b).ok_or("not Ultra HDR")?;
    let (w, h) = image::ImageReader::new(std::io::Cursor::new(photo)).with_guessed_format().map_err(|e| e.to_string())?.into_dimensions().map_err(|e| e.to_string())?;
    let mut g = crate::decode::decode_full(gain, "x.jpg")?;
    let gray = !g.color().has_color();
    turn.after(transform::exif_turn(photo)).apply(&mut g);
    // The gain map's share of the photo, long side to long side, kept.
    let k = g.width().max(g.height()) as f32 / w.max(h) as f32;
    let size = |side: u32| ((side as f32 * k).round() as u32).max(1);
    if let Some((x, y, cw, ch)) = cut {
        let at = |v: u32| (v as f32 * k).round() as u32;
        let (gx, gy) = (at(x).min(g.width() - 1), at(y).min(g.height() - 1));
        g = g.crop_imm(gx, gy, size(cw).min(g.width() - gx), size(ch).min(g.height() - gy));
    }
    let (gw, gh) = gain_size((g.width(), g.height()), (image.width(), image.height()), k)?;
    if (gw, gh) != (g.width(), g.height()) {
        g = g.resize_exact(gw, gh, image::imageops::FilterType::Triangle);
    }
    rebuilt(photo, image, o, gain, g, gray, (sidecar, cut.is_some(), cut.is_some() || turn.upside_down()))
}

/// An Ultra HDR original as "Save in another format" needs it to write a JPEG still Ultra HDR
/// (#66), as Convert and resize does (`resized`): the file, and what the editor did to the photo
/// when the page was opened from it (none from the viewer).
pub struct Source {
    file: std::sync::Arc<Vec<u8>>,
    edits: Vec<Edit>,
    holes: Vec<[f32; 4]>,
    size: Option<(u32, u32)>,
    sidecar: Option<Vec<u8>>,
    edited: bool,
    /// The memory `write` needs, when it is to be asked about before it (`needing`).
    pub large: Option<u64>,
}

impl Source {
    /// `None` if `file` is not an Ultra HDR JPEG. `edits` and `holes` as `edited` takes them.
    pub fn of(file: std::sync::Arc<Vec<u8>>, edits: Vec<Edit>, holes: Vec<[f32; 4]>) -> Option<Source> {
        is(&file).then_some(Source { file, edits, holes, size: None, sidecar: None, edited: false, large: None })
    }

    /// `large`: the memory `write` needs, its gain map decoded too, when that is too much to start without
    /// asking (`save_back::edit_too_large`). Not for the editor, which asked as it opened.
    pub fn needing(self, large: Option<u64>) -> Source {
        Source { large, ..self }
    }

    /// The photo resized in the editor before the edits, as `edited` takes it.
    pub fn sized(self, size: Option<(u32, u32)>) -> Source {
        Source { size, ..self }
    }

    /// The XMP of the photo's sidecar (#24), joined to the file's in what `write` writes
    /// (`Original::sidecar`).
    pub fn beside(self, sidecar: Option<Vec<u8>>) -> Source {
        Source { sidecar, ..self }
    }

    /// Whether the editor changed the picture (`Original::edited`), more than turning it.
    pub fn changed(self, edited: bool) -> Source {
        Source { edited, ..self }
    }

    /// `gain_has_place` of this photo.
    pub fn gain_has_place(&self) -> bool {
        gain_has_place(&self.file, self.edited)
    }

    /// `image` (the original decoded upright, or the editor's result) written as JPEG with `o`,
    /// turned by `o.turn` (the viewer's; the editor's turn is in its edits), with the gain map
    /// done the same way.
    pub fn write(&self, image: &DynamicImage, o: &Options) -> Result<Vec<u8>, String> {
        // Turned from `image` itself, not from a copy of it (audit 3.11).
        let image = o.turn.turned(image).unwrap_or_else(|| image.clone());
        let plain = Options { turn: Turn::default(), ..*o };
        let sidecar = self.sidecar.as_deref();
        if self.edits.is_empty() {
            resized(&self.file, image, o.turn, None, &plain, sidecar)
        } else {
            edited_with(&self.file, image, &self.edits, &self.holes, &plain, self.size, (sidecar, self.edited))
        }
    }
}

/// Whether the metadata of the gain map of the Ultra HDR JPEG `file`, which are kept with it, say where
/// the photo was taken (`Original::has_place`); of a picture `edited`, those that stay.
pub fn gain_has_place(file: &[u8], edited: bool) -> bool {
    split(file).is_some_and(|(_, gain)| Original::with_meta(DynamicImage::new_rgb8(1, 1), gain).changed(edited).has_place(Format::Jpeg))
}

/// The size of the gain map, now `from`, for a photo resized to `w` × `h`: `k` times it. Refused over
/// `pixel_limit`, as the picture resized one side at a time on the way: a file can hold a gain
/// map much larger than its photo, or of another shape.
fn gain_size(from: (u32, u32), (w, h): (u32, u32), k: f32) -> Result<(u32, u32), String> {
    let side = |v: u32| ((v as f32 * k).round() as u32).max(1);
    let (w, h) = (side(w), side(h));
    crate::pixel_limit::check(w.max(from.0).into(), h.max(from.1).into())?;
    Ok((w, h))
}

/// The new photo `image` (encoded with `o`) and gain map `g` (at the old one's quality, grey if
/// it was) in one Ultra HDR file, each with the segments of the old `photo` and `gain`. The XMP
/// of the photo's `sidecar` (#24) joins the photo's own (`xmp::joined`): what describes the gain
/// map stays the photo's, the choice of `o.meta` applies to both. `edited`: the editor changed the
/// picture, and no other of the original's goes with it (`Original::edited`). `part`: a part of it, or
/// upside down, no longer a panorama (`Original::part`).
fn rebuilt(photo: &[u8], image: DynamicImage, o: &Options, gain: &[u8], mut g: DynamicImage, gray: bool, (sidecar, edited, part): (Option<&[u8]>, bool, bool)) -> Result<Vec<u8>, String> {
    if gray {
        g = DynamicImage::ImageLuma8(g.to_luma8());
    }
    // The gain map is a JPEG with metadata of its own: without the place as the photo.
    let meta = if o.meta == crate::meta_strip::Keep::NoPlace { o.meta } else { crate::meta_strip::Keep::All };
    let like = crate::encode::jpeg_quality::like(gain, Options { format: Format::Jpeg, meta, ..Options::default() });
    let new_photo = keep_segments(photo, Original::with_meta_beside(image, photo, "", sidecar).changed(edited).part(part).encode(o)?, o.meta == crate::meta_strip::Keep::All, edited);
    let new_gain = keep_segments(gain, Original::with_meta(g, gain).changed(edited).encode(&like)?, meta == crate::meta_strip::Keep::All, edited);
    assemble(new_photo, &new_gain)
}

/// Gain 0 on every pixel of `g` that a hole touches even in part, `kx`, `ky` its pixels per pixel
/// of the photo: the gain map is smaller than the photo, a pixel of it covers several.
fn lowest_gain(g: &mut DynamicImage, holes: &[[f32; 4]], kx: f32, ky: f32) {
    use image::GenericImage;
    for &[l, t, r, b] in holes {
        let x0 = ((l * kx).floor().max(0.0) as u32).min(g.width());
        let y0 = ((t * ky).floor().max(0.0) as u32).min(g.height());
        let x1 = ((r * kx).ceil().max(0.0) as u32).min(g.width());
        let y1 = ((b * ky).ceil().max(0.0) as u32).min(g.height());
        for (x, y) in (x0..x1).flat_map(|x| (y0..y1).map(move |y| (x, y))) {
            g.put_pixel(x, y, image::Rgba([0, 0, 0, 255]));
        }
    }
}

/// The photo and the gain map (without the padding or the video after it), if it is an Ultra
/// HDR file.
pub(crate) fn split(b: &[u8]) -> Option<(&[u8], &[u8])> {
    let p = parts(b)?;
    let gain = &b[p.gain..p.end];
    let end = gain.len() - gain.iter().rev().take_while(|&&x| x == 0).count();
    Some((&b[..p.gain], &gain[..end]))
}

/// The new photo (with the old one's XMP and MPF) and the new gain map in one file: lengths
/// and offsets written again.
fn assemble(mut photo: Vec<u8>, gain: &[u8]) -> Result<Vec<u8>, String> {
    set_xmp_length(&mut photo, gain.len())?;
    let m = mpf(&photo).filter(|m| m.inside && m.images == 2).ok_or("Ultra HDR: MPF lost")?;
    let photo_len = photo.len();
    // First the photo (offset 0), then the gain map right after it.
    write_u32(&mut photo, m.table + 4, photo_len as u32, m.little);
    write_u32(&mut photo, m.table + 8, 0, m.little);
    write_u32(&mut photo, m.table + 16 + 4, gain.len() as u32, m.little);
    write_u32(&mut photo, m.table + 16 + 8, (photo_len - m.tiff) as u32, m.little);
    photo.extend_from_slice(gain);
    Ok(photo)
}

/// One of the two pictures turned: without encoding again when its size allows it, otherwise
/// at its own quality and subsampling; the segments the turn left out (XMP, MPF…) put back.
fn one(jpeg: &[u8], turn: Turn, lossless: impl FnOnce(&[u8]) -> Option<Vec<u8>>) -> Result<(Vec<u8>, bool), String> {
    let (out, lossy) = match lossless(jpeg) {
        Some(out) => (out, false),
        None => {
            let mut img = crate::decode::decode_full(jpeg, "x.jpg")?;
            turn.apply(&mut img);
            let o = crate::encode::jpeg_quality::like(jpeg, Options { format: Format::Jpeg, ..Options::default() });
            (Original::with_meta(img, jpeg).encode(&o)?, true)
        }
    };
    Ok((keep_segments(jpeg, out, true, false), lossy))
}

/// `out` with the APP segments of `from` it does not have, after its own: the encoder writes
/// only JFIF, EXIF and the colour profile.
/// `all` false: the metadata was chosen (#55), the EXIF, XMP and IPTC of `from` are not copied.
/// `edited`: the editor changed the picture, and only what keeps it Ultra HDR is copied (the MPF,
/// the gain map's ISO 21496-1 data); the others may hold a picture of the original.
fn keep_segments(from: &[u8], mut out: Vec<u8>, all: bool, edited: bool) -> Vec<u8> {
    // A segment is known by its marker and signature ("Exif", "MPF", the XMP namespace…), up to
    // the first zero byte: the EXIF of the turned photo has another orientation.
    let key = |b: &[u8], (m, s, e): (u8, usize, usize)| (m, b[s + 4..e].iter().take(40).take_while(|&&c| c != 0).copied().collect::<Vec<u8>>());
    let have: Vec<_> = segments(&out).into_iter().map(|s| key(&out, s)).collect();
    let missing: Vec<u8> = segments(from)
        .into_iter()
        .filter(|&(m, ..)| (0xE0..=0xEF).contains(&m) && (all || !matches!(m, 0xE1 | 0xED)))
        .filter(|&(m, s, e)| !edited || (m == 0xE2 && (from[s + 4..e].starts_with(b"MPF\0") || from[s + 4..e].starts_with(ISO_GAIN_MAP))))
        // The extended XMP is in the main packet of `out`, or in segments of its own there.
        .filter(|&(m, s, e)| !(m == 0xE1 && from[s + 4..e].starts_with(crate::meta_write::JPEG_XMP_EXT)))
        .filter(|&s| !have.contains(&key(from, s)))
        .flat_map(|(m, s, e)| match from[s + 4..e].strip_prefix(crate::meta_write::JPEG_PHOTOSHOP) {
            // The Photoshop block without the original's thumbnails, none if nothing else (#219).
            Some(irb) if m == 0xED => crate::meta_write::fit_irb(irb).map_or_else(Vec::new, |x| segment_of(0xED, &[crate::meta_write::JPEG_PHOTOSHOP, &x].concat())),
            _ => from[s..e].to_vec(),
        })
        .collect();
    let at = segments(&out).into_iter().take_while(|&(m, ..)| (0xE0..=0xEF).contains(&m)).last().map_or(2, |(_, _, e)| e);
    out.splice(at..at, missing);
    out
}

/// A JPEG segment: marker, length, `body`.
fn segment_of(marker: u8, body: &[u8]) -> Vec<u8> {
    [&[0xFF, marker][..], &((body.len() + 2) as u16).to_be_bytes(), body].concat()
}

/// The MPF segment of a JPEG.
struct Mpf {
    /// Start of its TIFF header: the offsets of the images count from here.
    tiff: usize,
    /// Start of the table of images, 16 bytes each.
    table: usize,
    images: usize,
    little: bool,
    /// Its directory and its table are in the segment, as a camera writes them: they are still
    /// there when the segment is copied to another photo.
    inside: bool,
}

fn mpf(b: &[u8]) -> Option<Mpf> {
    let (_, s, end) = segments(b).into_iter().find(|&(m, s, e)| m == 0xE2 && b[s + 4..e].starts_with(b"MPF\0"))?;
    let tiff = s + 8;
    let little = match b.get(tiff..tiff + 2)? {
        b"II" => true,
        b"MM" => false,
        _ => return None,
    };
    let ifd = tiff + u32_at(b, tiff + 4, little)? as usize;
    let count = u16_at(b, ifd, little)? as usize;
    // MPEntry: the table's length in the count field, its place where the offset says.
    let e = (0..count).map(|k| ifd + 2 + k * 12).find(|&e| u16_at(b, e, little) == Some(0xB002))?;
    let len = u32_at(b, e + 4, little)? as usize;
    let table = tiff + u32_at(b, e + 8, little)? as usize;
    let inside = ifd + 2 + count * 12 <= end && table + len <= end;
    (len.is_multiple_of(16) && table + len <= b.len()).then_some(Mpf { tiff, table, images: len / 16, little, inside })
}

/// In the XMP of the photo, the length of the gain map (`Item:Length` of the item whose
/// `Item:Semantic` is "GainMap"); the segment's length follows. An error, the file as it was, when
/// the packet no longer fits its segment (#219).
fn set_xmp_length(b: &mut Vec<u8>, len: usize) -> Result<(), String> {
    let Some((_, s, e)) = segments(b).into_iter().find(|&(m, s, e)| m == 0xE1 && b[s + 4..e].starts_with(b"http://ns.adobe.com/xap/1.0/\0")) else { return Ok(()) };
    let body = &b[s + 4..e];
    let Some(at) = find(body, b"Item:Semantic=\"GainMap\"") else { return Ok(()) };
    // The element around it: from its '<' to its '>'.
    let open = body[..at].iter().rposition(|&c| c == b'<').unwrap_or(0);
    let close = at + find(&body[at..], b">").unwrap_or(body.len() - at);
    let Some(l) = find(&body[open..close], b"Item:Length=\"") else { return Ok(()) };
    let start = open + l + b"Item:Length=\"".len();
    let Some(q) = find(&body[start..], b"\"") else { return Ok(()) };
    let mut new_body = body[..start].to_vec();
    new_body.extend_from_slice(len.to_string().as_bytes());
    new_body.extend_from_slice(&body[start + q..]);
    let length = u16::try_from(new_body.len() + 2).map_err(|_| "Ultra HDR: XMP too long")?;
    let mut segment = vec![0xFF, 0xE1];
    segment.extend_from_slice(&length.to_be_bytes());
    segment.extend_from_slice(&new_body);
    b.splice(s..e, segment);
    Ok(())
}

fn write_u32(b: &mut [u8], at: usize, v: u32, little: bool) {
    b[at..at + 4].copy_from_slice(&crate::binary::long(v, little));
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use image::{DynamicImage, GenericImageView};

    /// `jpeg` with two fill bytes (0xFF before a marker, allowed by the JPEG standard, B.1.1.2)
    /// before its first segment, as `FF D8 FF FF FF E1`: the offsets inside the file stay as they
    /// were, MPF's included (Q31).
    pub(crate) fn with_fill(jpeg: &[u8]) -> Vec<u8> {
        [&jpeg[..2], &[0xFF, 0xFF], &jpeg[2..]].concat()
    }

    /// An Ultra HDR photo with fill bytes before its segments is known as one, and its segments
    /// are copied to the photo written again (Q31).
    #[test]
    fn ultra_hdr_with_fill_bytes() {
        let file = sample(64, 48);
        let filled = with_fill(&file);
        assert!(is(&file) && other_pictures(&file));
        assert!(is(&filled) && other_pictures(&filled));
        let out = jpeg(64, 48);
        let kept = keep_segments(&file, out.clone(), true, false);
        assert!(kept.len() > out.len() + 100, "nothing copied from the sample");
        assert_eq!(keep_segments(&filled, out, true, false), kept);
    }

    /// Data of another kind between the photo and its gain map: not taken for an Ultra HDR that a
    /// turn keeps whole, as the file written has the two pictures one after the other. Zeros there
    /// are only padding.
    #[test]
    fn data_before_the_gain_map() {
        let file = sample(64, 48);
        let (m, gain) = (mpf_at(&file), parts(&file).unwrap().gain);
        for (between, known) in [(0u8, true), (7, false)] {
            let mut f = [&file[..gain], &[between; 100], &file[gain..]].concat();
            write_u32(&mut f, m.table + 16 + 8, (gain + 100 - m.tiff) as u32, true);
            assert_eq!((is(&f), other_pictures(&f)), (known, true), "bytes {between} between");
        }
    }

    fn jpeg(w: u32, h: u32) -> Vec<u8> {
        let img = DynamicImage::ImageRgb8(image::RgbImage::from_fn(w, h, |x, y| image::Rgb([(x * 4) as u8, (y * 4) as u8, 50])));
        let mut v = Vec::new();
        img.write_to(&mut std::io::Cursor::new(&mut v), image::ImageFormat::Jpeg).unwrap();
        v
    }

    fn segment(marker: u8, body: &[u8]) -> Vec<u8> {
        [&[0xFF, marker][..], &((body.len() + 2) as u16).to_be_bytes(), body].concat()
    }

    /// An Ultra HDR file as phones write it: XMP with the container directory and MPF in the
    /// photo, the gain map after it.
    pub(crate) fn sample(w: u32, h: u32) -> Vec<u8> {
        sample_with(w, h, |len| format!(
            "<x:xmpmeta><rdf:Description xmlns:exif=\"http://ns.adobe.com/exif/1.0/\" xmlns:crs=\"http://ns.adobe.com/camera-raw-settings/1.0/\" exif:PixelXDimension=\"{w}\" crs:HasCrop=\"True\"/><rdf:Seq><rdf:li><Container:Item Item:Semantic=\"Primary\" Item:Mime=\"image/jpeg\"/></rdf:li><rdf:li><Container:Item Item:Semantic=\"GainMap\" Item:Mime=\"image/jpeg\" Item:Length=\"{len}\"/></rdf:li></rdf:Seq><hdrgm:Version>1.0</hdrgm:Version></x:xmpmeta>"
        ))
    }

    /// As `sample`, the photo's XMP packet made by `xmp` from the gain map's length.
    fn sample_with(w: u32, h: u32, xmp: impl FnOnce(usize) -> String) -> Vec<u8> {
        let gain = jpeg(w / 2, h / 2);
        let xmp = [crate::meta_write::JPEG_XMP, xmp(gain.len()).as_bytes()].concat();
        // MPF: TIFF header, one IFD entry (MPEntry, 32 bytes at offset 26), then the table.
        let mut mpf = b"MPF\0II*\0".to_vec();
        mpf.extend_from_slice(&8u32.to_le_bytes());
        mpf.extend_from_slice(&1u16.to_le_bytes());
        mpf.extend_from_slice(&[0x02, 0xB0, 7, 0]);
        mpf.extend_from_slice(&32u32.to_le_bytes());
        mpf.extend_from_slice(&26u32.to_le_bytes());
        mpf.extend_from_slice(&0u32.to_le_bytes());
        mpf.extend_from_slice(&[0; 32]);
        let photo = jpeg(w, h);
        // IPTC and a Photoshop thumbnail of the photo, as Photoshop or Lightroom would leave.
        let irb = [crate::meta_write::JPEG_PHOTOSHOP, &crate::meta_write::resource(1036, &[7; 9]), &crate::meta_write::irb_of_iim(&iim())].concat();
        let mut photo = [&photo[..2], &segment(0xE1, &xmp), &segment(0xE2, &mpf), &segment(0xED, &irb), &photo[2..]].concat();
        let m = mpf_at(&photo);
        let len = photo.len();
        write_u32(&mut photo, m.table + 4, len as u32, true);
        write_u32(&mut photo, m.table + 16 + 4, gain.len() as u32, true);
        write_u32(&mut photo, m.table + 16 + 8, (len - m.tiff) as u32, true);
        photo.extend_from_slice(&gain);
        photo
    }

    /// The Ultra HDR `file` with the gain map `gain`, a JPEG, in place of its own.
    pub(crate) fn with_gain(file: &[u8], gain: &[u8]) -> Vec<u8> {
        assemble(split(file).unwrap().0.to_vec(), gain).unwrap()
    }

    /// The XMP of a phone's Ultra HDR photo (the gain map described as a Pixel does it), with
    /// the person's name and `extra` in its description.
    fn phone_xmp(len: usize, extra: &str) -> String {
        format!(
            concat!(
                "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">",
                "<rdf:Description rdf:about=\"\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:exif=\"http://ns.adobe.com/exif/1.0/\" ",
                "xmlns:hdrgm=\"http://ns.adobe.com/hdr-gain-map/1.0/\" xmlns:Container=\"http://ns.google.com/photos/1.0/container/\" ",
                "xmlns:Item=\"http://ns.google.com/photos/1.0/container/item/\" hdrgm:Version=\"1.0\">{}",
                "<Container:Directory><rdf:Seq><rdf:li rdf:parseType=\"Resource\"><Container:Item Item:Semantic=\"Primary\" Item:Mime=\"image/jpeg\"/></rdf:li>",
                "<rdf:li rdf:parseType=\"Resource\"><Container:Item Item:Semantic=\"GainMap\" Item:Mime=\"image/jpeg\" Item:Length=\"{}\"/></rdf:li></rdf:Seq></Container:Directory>",
                "</rdf:Description></rdf:RDF></x:xmpmeta>"
            ),
            extra, len
        )
    }

    /// The text of the XMP of a JPEG's picture.
    fn xmp_of(jpeg: &[u8]) -> String {
        let (_, s, e) = segments(jpeg).into_iter().find(|&(m, s, e)| m == 0xE1 && jpeg[s + 4..e].starts_with(crate::meta_write::JPEG_XMP)).expect("an XMP");
        String::from_utf8_lossy(&jpeg[s + 4 + crate::meta_write::JPEG_XMP.len()..e]).into_owned()
    }

    /// Audit 30/12 N31.d3 (D562): a part of an Ultra HDR panorama, or the whole of it upside down, is
    /// written without the Photo Sphere tags, also with the proportions of the whole; made smaller
    /// they stay.
    #[test]
    fn a_part_of_a_panorama_is_not_one() {
        use crate::batch::{Job, Size};
        use crate::meta_strip::Keep;
        let tags = format!(
            "<GPano:ProjectionType xmlns:GPano=\"{0}\">equirectangular</GPano:ProjectionType><GPano:FullPanoWidthPixels xmlns:GPano=\"{0}\">400</GPano:FullPanoWidthPixels><GPano:FullPanoHeightPixels xmlns:GPano=\"{0}\">200</GPano:FullPanoHeightPixels>",
            crate::pano::GPANO
        );
        let file = sample_with(400, 200, |len| phone_xmp(len, &tags));
        let image = crate::decode::decode_full(&file, "a.jpg").unwrap();
        let kept = |out: Vec<u8>| {
            assert!(is(&out), "no longer Ultra HDR");
            xmp_of(split(&out).unwrap().0).contains("ProjectionType")
        };
        let whole = Edit { turn: Turn::default(), angle: 0.0, crop: Crop::centred(400.0, 200.0), fill: None };
        let half = Edit { turn: Turn::default().then(transform::Op::Half), ..whole };
        for (edit, stays) in [(whole, true), (half, false), (Edit { crop: Crop::centred(200.0, 100.0), ..whole }, false)] {
            let mut made = image.clone();
            edit.apply(&mut made);
            assert_eq!(kept(edited(&file, made, &[edit], &[], None, Keep::All, (None, true)).unwrap()), stays, "{edit:?}");
        }
        for (size, stays) in [(Size::Fit(200, 200), true), (Size::Crop(396, 200), false)] {
            let job = Job { size, format: Some(Format::Jpeg), ..Default::default() };
            assert_eq!(kept(crate::batch::convert(&file, "a.jpg", &job).unwrap().1), stays, "{size:?}");
        }
        // Save in another format, turned in the viewer.
        let o = Options { format: Format::Jpeg, turn: Turn::default().then(transform::Op::Half), ..Options::default() };
        assert!(!kept(Source::of(std::sync::Arc::new(file.clone()), Vec::new(), Vec::new()).unwrap().write(&image, &o).unwrap()), "upside down");
    }

    /// The copy of an Ultra HDR photo with a sidecar (#24) has what the sidecar says, as every
    /// other copy: Convert and resize, a lossless turn, Save in another format, the editor. The
    /// gain map is described once, by the copy's own XMP (the sidecar's description of the
    /// original's, as exiftool copies it, goes); "All but the place" leaves out the sidecar's place
    /// too. A plain JPEG turned without loss gets the sidecar's XMP too.
    #[test]
    fn sidecar_in_the_copies() {
        use crate::meta_strip::Keep;
        let file = sample_with(64, 32, |len| phone_xmp(len, "<dc:creator><rdf:Seq><rdf:li>Ann</rdf:li></rdf:Seq></dc:creator>"));
        // Made-up position, in the open sea.
        let side = phone_xmp(999_999, "<dc:title><rdf:Alt><rdf:li xml:lang=\"x-default\">From the sidecar</rdf:li></rdf:Alt></dc:title><exif:GPSLatitude>12,20.0N</exif:GPSLatitude><exif:GPSLongitude>67,52.0E</exif:GPSLongitude>");
        let side = Some(side.as_bytes());
        let cw = Turn::default().then(transform::Op::Cw);
        let image = crate::decode::decode_full(&file, "a.jpg").unwrap();
        let opts = |meta| Options { format: Format::Jpeg, meta, ..Options::default() };
        let job = |format, turn, meta| crate::batch::Job { format, turn, options: opts(meta), ..Default::default() };
        let batch = |j: crate::batch::Job| crate::batch::convert_with(&file, "a.jpg", &j, &|_| None, side).unwrap().1;
        let edit = Edit { turn: Turn::default(), angle: 0.0, crop: Crop::centred(64.0, 32.0), fill: None };
        let copies = [
            ("resized", batch(job(Some(Format::Jpeg), Turn::default(), Keep::All)), true),
            ("resized, no place", batch(job(Some(Format::Jpeg), Turn::default(), Keep::NoPlace)), false),
            ("turned", batch(job(None, cw, Keep::All)), true),
            ("save as", Source::of(std::sync::Arc::new(file.clone()), Vec::new(), Vec::new()).unwrap().beside(side.map(<[u8]>::to_vec)).write(&image, &opts(Keep::All)).unwrap(), true),
            ("editor", edited(&file, image.clone(), &[edit], &[], None, Keep::All, (side, true)).unwrap(), true),
            ("editor, no place", edited(&file, image.clone(), &[edit], &[], None, Keep::NoPlace, (side, true)).unwrap(), false),
        ];
        for (name, out, place) in copies {
            let (photo, gain) = split(&out).unwrap_or_else(|| panic!("{name}: no longer Ultra HDR"));
            let xmp = xmp_of(photo);
            let f = crate::xmp_fields::read(xmp.as_bytes());
            assert_eq!((f.title.as_deref(), f.creators), (Some("From the sidecar"), vec!["Ann".to_string()]), "{name}: {xmp}");
            assert_eq!(f.gps.is_some(), place, "{name}: {xmp}");
            assert_eq!((xmp.matches("Item:Semantic=\"GainMap\"").count(), xmp.matches("hdrgm:Version").count()), (1, 1), "{name}: {xmp}");
            assert!(xmp.contains(&format!("Item:Length=\"{}\"", gain.len())) && !xmp.contains("999999"), "{name}: {xmp}");
            // Only the description of the gain map declares its namespaces (Skia reads the first that does).
            assert_eq!(xmp.matches("xmlns:Container=").count(), 1, "{name}: {xmp}");
        }
        // A sidecar too large for a JPEG's XMP segment: its title in the extended XMP, the gain map
        // still described in the main packet (`xmp_ext`).
        let long = "x".repeat(70_000);
        let big = phone_xmp(1, &format!("<dc:title><rdf:Alt><rdf:li xml:lang=\"x-default\">{long}</rdf:li></rdf:Alt></dc:title>"));
        for j in [job(Some(Format::Jpeg), Turn::default(), Keep::All), job(None, cw, Keep::All)] {
            let out = crate::batch::convert_with(&file, "a.jpg", &j, &|_| None, Some(big.as_bytes())).unwrap().1;
            let (photo, gain) = split(&out).expect("still Ultra HDR");
            let xmp = xmp_of(photo);
            assert!(xmp.contains("<rdf:li>Ann</rdf:li>") && xmp.contains("HasExtendedXMP") && xmp.contains(&format!("Item:Length=\"{}\"", gain.len())), "{xmp}");
            let whole = crate::meta_write::jpeg_xmp_whole(photo).unwrap();
            assert_eq!(crate::xmp_fields::read(&whole).title.as_deref(), Some(long.as_str()));
        }
        let bare = batch(job(Some(Format::Jpeg), Turn::default(), Keep::Nothing));
        assert!(!is(&bare) && !String::from_utf8_lossy(&bare).contains("From the sidecar"), "nothing kept");
        let plain = jpeg(64, 32);
        let (turned, lossy) = crate::save_back::turned_file_beside(&plain, "a.jpg", cw, side).unwrap();
        let f = crate::xmp_fields::read(xmp_of(&turned).as_bytes());
        assert!(!lossy && f.title.as_deref() == Some("From the sidecar") && !xmp_of(&turned).contains("GainMap"), "plain JPEG: {}", xmp_of(&turned));
    }

    /// The place in the metadata of the gain map, a JPEG of its own (its XMP and its Photoshop block
    /// here), goes from the copies without the place, and what describes the gain map stays; with
    /// everything kept, both stay.
    #[test]
    fn place_out_of_the_gain_map() {
        use crate::meta_strip::Keep;
        let file = placed_gain(64, 32);
        let image = crate::decode::decode_full(&file, "a.jpg").unwrap();
        let edit = Edit { turn: Turn::default(), angle: 0.0, crop: Crop::centred(64.0, 32.0), fill: None };
        for (keep, left) in [(Keep::All, 2), (Keep::NoPlace, 0)] {
            let o = Options { format: Format::Jpeg, meta: keep, ..Options::default() };
            for (what, out, left) in [
                ("resized", resized(&file, image.clone(), Turn::default(), None, &o, None).unwrap(), left),
                ("editor, turned", edited(&file, image.clone(), &[edit], &[], None, keep, (None, false)).unwrap(), left),
                // Of a picture changed the block's copies go anyway (`irb_without_pictures`).
                ("editor", edited(&file, image.clone(), &[edit], &[], None, keep, (None, true)).unwrap(), left / 2),
            ] {
                let (_, gain) = split(&out).unwrap_or_else(|| panic!("{what}: no longer Ultra HDR"));
                let text = String::from_utf8_lossy(gain);
                assert_eq!(text.matches("12,20.0N").count(), left, "{what}, {keep:?}: {text}");
                assert!(xmp_of(gain).contains("hdrgm:Version=\"1.0\""), "{what}, {keep:?}");
            }
        }
    }

    /// An Ultra HDR photo with a place only in the metadata of its gain map: its XMP and its Photoshop
    /// block.
    pub(crate) fn placed_gain(w: u32, h: u32) -> Vec<u8> {
        use crate::meta_write::{JPEG_PHOTOSHOP, JPEG_XMP, resource};
        // Made-up position, in the open sea.
        let place = "<exif:GPSLatitude>12,20.0N</exif:GPSLatitude><exif:GPSLongitude>67,52.0E</exif:GPSLongitude>";
        let file = sample_with(w, h, |len| phone_xmp(len, ""));
        let gain = split(&file).unwrap().1.to_vec();
        let (xmp, irb) = (phone_xmp(1, place), resource(1060, phone_xmp(1, place).as_bytes()));
        let gain = [&gain[..2], &segment(0xE1, &[JPEG_XMP, xmp.as_bytes()].concat()), &segment(0xED, &[JPEG_PHOTOSHOP, &irb].concat()), &gain[2..]].concat();
        with_gain(&file, &gain)
    }

    /// LUOGOHDR: a place only in the metadata of the gain map is said by the yellow line of Save as…,
    /// for a JPEG, which has the gain map, and not for another format, which has only the photo.
    #[test]
    fn place_of_the_gain_map_is_said() {
        for (file, place) in [(placed_gain(64, 32), true), (sample_with(64, 32, |len| phone_xmp(len, "")), false)] {
            let image = crate::decode::decode_full(&file, "a.jpg").unwrap();
            let mut original = Original::with_meta(image, &file).alone();
            assert!(!original.has_place(Format::Jpeg), "the photo alone has none");
            for edited in [false, true] {
                original.hdr = Source::of(std::sync::Arc::new(file.clone()), Vec::new(), Vec::new()).map(|s| std::sync::Arc::new(s.changed(edited)));
                assert!(original.hdr.is_some());
                assert_eq!((original.has_place(Format::Jpeg), original.has_place(Format::Png)), (place, false), "edited {edited}");
            }
        }
    }

    fn iim() -> Vec<u8> {
        crate::xmp::tests::iim(&[(80, "Ann")])
    }

    /// The photo's XMP and IPTC fit it: its width, Camera Raw marked as applied, the IPTC without
    /// thumbnail.
    fn fitted(photo: &[u8], w: u32) {
        let xmp = String::from_utf8_lossy(photo).into_owned();
        assert!(xmp.contains(&format!("exif:PixelXDimension=\"{w}\"")) && xmp.contains("crs:AlreadyApplied=\"True\""), "{xmp}");
        let (_, s, e) = segments(photo).into_iter().find(|&(m, ..)| m == 0xED).expect("IPTC kept");
        assert_eq!(&photo[s + 4..e], [crate::meta_write::JPEG_PHOTOSHOP, &crate::meta_write::irb_of_iim(&iim())].concat());
    }

    fn mpf_at(b: &[u8]) -> Mpf {
        mpf(b).unwrap()
    }

    /// Lengths and offsets after a turn point at the turned gain map, both pictures turned the
    /// same way, without encoding again (sizes multiple of 16); padding after it is fine. A plain
    /// JPEG is not an Ultra HDR one.
    #[test]
    fn turn_ultra_hdr() {
        let file = sample(64, 32);
        assert!(is(&file) && is(&[file.as_slice(), &[0; 8]].concat()));
        assert!(!is(&jpeg(64, 32)));
        let (out, lossy) = turned(&file, Turn::default().then(transform::Op::Cw), None).unwrap().unwrap();
        assert!(!lossy);
        let p = parts(&out).expect("still Ultra HDR");
        let photo = image::load_from_memory(&out[..p.gain]).unwrap();
        let gain = image::load_from_memory(&out[p.gain..]).unwrap();
        assert_eq!((photo.dimensions(), gain.dimensions()), ((32, 64), (16, 32)));
        let xmp = String::from_utf8_lossy(&out[..p.gain]).into_owned();
        assert!(xmp.contains(&format!("Item:Semantic=\"GainMap\" Item:Mime=\"image/jpeg\" Item:Length=\"{}\"", out.len() - p.gain)));
        fitted(&out[..p.gain], 32);
        // Saving goes through it, and the whole file is still read as the photo.
        let (saved, _) = crate::save_back::turned_file(&file, "a.jpg", Turn::default().then(transform::Op::Cw)).unwrap();
        assert_eq!(saved, out);
        // A size that is not a multiple of the blocks: encoded again, still Ultra HDR.
        let (out, lossy) = turned(&sample(72, 40), Turn::default().then(transform::Op::FlipH), None).unwrap().unwrap();
        assert!(lossy && is(&out));
        fitted(&out[..parts(&out).unwrap().gain], 72);
    }

    /// Rotate and crop: the gain map gets the edit at its scale, the file stays Ultra HDR.
    #[test]
    fn edit_ultra_hdr() {
        let file = sample(64, 32);
        let mut img = crate::decode::decode_full(&file, "a.jpg").unwrap();
        let e = Edit { turn: Turn::default().then(transform::Op::Cw), angle: 10.0, crop: Crop::centred(20.0, 40.0), fill: Some([255; 3]) };
        e.apply(&mut img);
        let out = edited(&file, img, &[e], &[], None, crate::meta_strip::Keep::All, (None, true)).unwrap();
        let p = parts(&out).expect("still Ultra HDR");
        let photo = image::load_from_memory(&out[..p.gain]).unwrap();
        let gain = image::load_from_memory(&out[p.gain..]).unwrap();
        assert_eq!((photo.dimensions(), gain.dimensions()), ((20, 40), (10, 20)));
        let xmp = String::from_utf8_lossy(&out[..p.gain]).into_owned();
        assert!(xmp.contains(&format!("Item:Length=\"{}\"", out.len() - p.gain)));
        fitted(&out[..p.gain], 20);
    }

    /// A Motion Photo that is also Ultra HDR (Pixel, Xiaomi): its video after the gain map (#54).
    /// The gain map is found; the editor's copy keeps it, without the video; a lossless turn keeps
    /// the video too, shown turned as the photo, with the same length. Random bytes after the gain
    /// map are still not Ultra HDR.
    #[test]
    fn video_after_gain_map() {
        let file = sample(64, 32);
        let video = crate::mp4::tests::video(160, 90);
        let motion = [file.as_slice(), &video].concat();
        assert!(is(&motion) && split(&motion) == split(&file));
        assert!(!is(&[file.as_slice(), &[7; 40]].concat()));
        let img = crate::decode::decode_full(&motion, "a.jpg").unwrap();
        let out = edited(&motion, img, &[Edit { turn: Turn::default(), angle: 0.0, crop: Crop::centred(64.0, 32.0), fill: None }], &[], None, crate::meta_strip::Keep::All, (None, true)).unwrap();
        assert!(is(&out) && !out.windows(4).any(|w| w == b"ftyp"));
        let cw = Turn::default().then(transform::Op::Cw);
        let (out, _) = turned(&motion, cw, None).unwrap().unwrap();
        let p = parts(&out).expect("still Ultra HDR");
        assert!(p.video && out.len() - p.end == video.len());
        assert_eq!(&out[p.end..], crate::mp4::turned(&video, cw).unwrap());
    }

    /// A Motion Photo without a gain map (older Pixels, Samsung with its own data before the
    /// video): turned whole, the photo without re-encoding, the XMP still describing the video,
    /// what follows the photo of the same length, the video shown turned. Not with an MPF segment
    /// (its pictures would move), not with zeros or random bytes after the photo. Convert, only
    /// turned, writes the same file.
    #[test]
    fn motion_photo_without_gain_map() {
        let xmp = "http://ns.adobe.com/xap/1.0/\0<x:xmpmeta><rdf:Description GCamera:MotionPhoto=\"1\"/><rdf:Seq><rdf:li><Container:Item Item:Semantic=\"Primary\" Item:Mime=\"image/jpeg\"/></rdf:li><rdf:li><Container:Item Item:Semantic=\"MotionPhoto\" Item:Mime=\"video/mp4\" Item:Length=\"999\"/></rdf:li></rdf:Seq></x:xmpmeta>";
        let plain = jpeg(32, 16);
        let photo = [&plain[..2], &segment(0xE1, xmp.as_bytes()), &plain[2..]].concat();
        let video = crate::mp4::tests::video(160, 90);
        let cw = Turn::default().then(transform::Op::Cw);
        for maker in [&b""[..], &b"\0\0\x01\x0aMotionPhoto_Data"[..]] {
            let file = [photo.as_slice(), maker, &video].concat();
            assert!(turns_whole(&file) && !is(&file) && !crate::save_back::can_turn_in_place(&file, "a.jpg"));
            let (out, lossy) = turned(&file, cw, None).unwrap().unwrap();
            assert!(!lossy);
            let (end, at) = motion_parts(&out).expect("still a Motion Photo");
            assert_eq!(image::load_from_memory(&out[..end]).unwrap().dimensions(), (16, 32));
            assert!(String::from_utf8_lossy(&out[..end]).contains("Item:Semantic=\"MotionPhoto\""), "the XMP still describes the video");
            assert_eq!((&out[end..at], out.len() - end), (maker, file.len() - photo.len()));
            assert_eq!(&out[at..], crate::mp4::turned(&video, cw).unwrap());
            // The viewer's Save and Convert (only turned, same format) take the same path.
            assert_eq!(crate::save_back::turned_file(&file, "a.jpg", cw).unwrap().0, out);
            let job = crate::batch::Job { format: None, turn: cw, ..Default::default() };
            assert_eq!(crate::batch::convert(&file, "a.jpg", &job).unwrap().1, out);
        }
        assert!(!turns_whole(&photo) && !turns_whole(&[photo.as_slice(), &[0; 16]].concat()) && !turns_whole(&[photo.as_slice(), &[7; 40]].concat()));
        let mpf = [&photo[..2], &segment(0xE2, b"MPF\0II*\0"), &photo[2..], &video].concat();
        assert!(!turns_whole(&mpf));
        // A `ftyp` box without a video to turn after it: skipped as before, not an error.
        assert!(!turns_whole(&[photo.as_slice(), b"\0\0\0\x18ftypmp42\0\0\0\0isommp42", &[7; 64]].concat()));
    }

    /// Convert and resize (#65): turned and halved, the gain map turned and halved with it (its
    /// share of the photo kept), lengths right, still Ultra HDR, the XMP fitting the new photo.
    /// A gain map length with more digits in an XMP that fills its segment: the segment's length
    /// would not hold the packet. The file is left as it was, its segments still readable (#219).
    #[test]
    fn xmp_length_too_long_for_its_segment() {
        let head = "<x:xmpmeta><Container:Item Item:Semantic=\"GainMap\" Item:Length=\"1\"/>";
        let fill = crate::meta_write::JPEG_XMP_MAX - head.len() - "</x:xmpmeta>".len();
        let xmp = format!("{head}{}</x:xmpmeta>", " ".repeat(fill));
        let body = [crate::meta_write::JPEG_XMP, xmp.as_bytes()].concat();
        assert_eq!(body.len(), 65533);
        let mut b = [&[0xFF, 0xD8][..], &segment(0xE1, &body), &segment(0xFE, b"note"), &[0xFF, 0xDA, 0, 2]].concat();
        let _ = set_xmp_length(&mut b, 123_456);
        let s = segments(&b);
        assert_eq!(s.iter().map(|x| x.0).collect::<Vec<_>>(), [0xE1, 0xFE], "segments after the XMP lost");
    }

    /// The original's Photoshop block holds only thumbnails: the photo written again has none,
    /// and that block is not put back with its thumbnails (#219).
    #[test]
    fn photoshop_thumbnails_not_put_back() {
        let mut file = sample(64, 32);
        // The IPTC resource (1028) made a thumbnail (1033) of the same size.
        let at = file.windows(6).position(|w| w == b"8BIM\x04\x04").unwrap();
        file[at + 5] = 0x09;
        let img = crate::decode::decode_full(&file, "a.jpg").unwrap().resize_exact(32, 16, image::imageops::FilterType::Triangle);
        let out = resized(&file, img, Turn::default(), None, &Options::default(), None).unwrap();
        let p = parts(&out).expect("still Ultra HDR");
        assert!(segments(&out[..p.gain]).iter().all(|s| s.0 != 0xED), "the old Photoshop block is back");
    }

    #[test]
    fn resize_ultra_hdr() {
        let file = sample(64, 32);
        let cw = Turn::default().then(transform::Op::Cw);
        let mut img = crate::decode::decode_full(&file, "a.jpg").unwrap();
        cw.apply(&mut img);
        let img = img.resize_exact(16, 32, image::imageops::FilterType::Triangle);
        let out = resized(&file, img, cw, None, &Options::default(), None).unwrap();
        let p = parts(&out).expect("still Ultra HDR");
        let photo = image::load_from_memory(&out[..p.gain]).unwrap();
        let gain = image::load_from_memory(&out[p.gain..p.end]).unwrap();
        assert_eq!((photo.dimensions(), gain.dimensions()), ((16, 32), (8, 16)));
        let xmp = String::from_utf8_lossy(&out[..p.gain]).into_owned();
        assert!(xmp.contains(&format!("Item:Length=\"{}\"", p.end - p.gain)));
        fitted(&out[..p.gain], 16);
    }

    /// A gain map that declares more pixels than EyeCanSee opens (made up): the photo is refused
    /// with that error before any memory is asked for, turned, resized or edited.
    #[test]
    fn huge_gain_map_refused() {
        let file = sample(64, 32);
        // Neither of whole blocks nor within the limit, so that nothing turns it as it is.
        let huge = with_gain(&file, &transform::tests::declared(split(&file).unwrap().1, 60001, 60001));
        let image = || DynamicImage::new_rgb8(64, 32);
        let turn = Turn::default().then(transform::Op::Cw);
        let results = [
            turned(&huge, turn, None).unwrap().map(|r| r.0),
            resized(&huge, image(), turn, None, &Options::default(), None),
            edited(&huge, image(), &[], &[], None, crate::meta_strip::Keep::All, (None, true)),
        ];
        for r in results {
            assert!(r.as_ref().is_err_and(|e| crate::pixel_limit::is_too_large(e)), "{r:?}");
        }
    }

    /// The size of a new gain map: its share of the photo, but never over the limit, nor by way of a
    /// picture over it (a gain map much larger than its photo, or of another shape; sizes made up).
    #[test]
    fn new_gain_map_within_the_limit() {
        assert_eq!(gain_size((1008, 756), (2016, 1512), 0.25), Ok((504, 378)));
        assert_eq!(gain_size((16, 16), (1, 1), 0.01), Ok((1, 1)));
        for (from, photo, k) in [((20000, 20000), (10000, 10000), 200.0), ((65535, 16), (1, 30), 4096.0), ((16, 16), (u32::MAX, u32::MAX), 1.0)] {
            let r = gain_size(from, photo, k);
            assert!(r.as_ref().is_err_and(|e| crate::pixel_limit::is_too_large(e)), "{r:?}");
        }
    }

    /// The table of pictures outside the MPF segment (here in a comment after it, made up): in the
    /// photo written again those places hold other bytes. Not taken for Ultra HDR, nor written.
    #[test]
    fn table_outside_its_segment() {
        let file = sample(64, 32);
        let (photo, gain) = split(&file).unwrap();
        let m = mpf_at(photo);
        let (_, _, e) = segments(photo).into_iter().find(|&(m, s, e)| m == 0xE2 && photo[s + 4..e].starts_with(b"MPF\0")).unwrap();
        let comment = segment(0xFE, &photo[m.table..m.table + 32]);
        let mut moved = [&photo[..e], &comment, &photo[e..]].concat();
        // The field of the table: at 10 in the TIFF, its place at 18.
        write_u32(&mut moved, m.tiff + 18, (e + 4 - m.tiff) as u32, true);
        let end = moved.len();
        write_u32(&mut moved, e + 4 + 4, end as u32, true);
        write_u32(&mut moved, e + 4 + 16 + 8, (end - m.tiff) as u32, true);
        let whole = [&moved[..], gain].concat();
        assert!(!is(&whole), "taken for Ultra HDR");
        assert!(other_pictures(&whole), "its pictures are still seen");
        assert!(turned(&whole, Turn::default().then(transform::Op::Cw), None).is_none());
        assert!(assemble(moved, gain).is_err());
        // Nor with another number of pictures than two.
        let mut one = photo.to_vec();
        write_u32(&mut one, m.tiff + 14, 16, true);
        assert!(assemble(one, gain).is_err());
    }

    /// Save in another format (#66): from the viewer, turned and at the quality chosen, the gain
    /// map turned with the photo; from the editor, cropped as the photo. Still Ultra HDR, lengths
    /// right; a plain JPEG is no source.
    #[test]
    fn source_writes_ultra_hdr() {
        let file = std::sync::Arc::new(sample(64, 32));
        assert!(Source::of(std::sync::Arc::new(jpeg(64, 32)), Vec::new(), Vec::new()).is_none());
        let img = crate::decode::decode_full(&file, "a.jpg").unwrap();
        let viewer = Source::of(file.clone(), Vec::new(), Vec::new()).unwrap();
        let o = Options { jpeg_quality: 60, turn: Turn::default().then(transform::Op::Cw), ..Options::default() };
        let out = viewer.write(&img, &o).unwrap();
        let p = parts(&out).expect("still Ultra HDR");
        let photo = image::load_from_memory(&out[..p.gain]).unwrap();
        let gain = image::load_from_memory(&out[p.gain..p.end]).unwrap();
        assert_eq!((photo.dimensions(), gain.dimensions()), ((32, 64), (16, 32)));
        assert_eq!(crate::encode::jpeg_quality::of(&out[..p.gain]).map(|(q, _)| q), Some(60));
        let crop = Edit { turn: Turn::default(), angle: 0.0, crop: Crop::centred(32.0, 16.0), fill: None };
        let mut cropped = img.clone();
        crop.apply(&mut cropped);
        let editor = Source::of(file, vec![crop], Vec::new()).unwrap();
        let out = editor.write(&cropped, &Options::default()).unwrap();
        let p = parts(&out).expect("still Ultra HDR");
        assert_eq!(image::load_from_memory(&out[p.gain..p.end]).unwrap().dimensions(), (16, 8));
        let xmp = String::from_utf8_lossy(&out[..p.gain]).into_owned();
        assert!(xmp.contains(&format!("Item:Length=\"{}\"", p.end - p.gain)));
    }

    /// A hole gives gain 0 to every pixel of the gain map it touches even in part, and to no other.
    #[test]
    fn lowest_gain_where_touched() {
        let mut g = DynamicImage::ImageLuma8(image::GrayImage::from_pixel(20, 10, image::Luma([90])));
        // Half the size of the photo: 10.5..21 × 4..8.2 of the photo is 5.25..10.5 × 2..4.1.
        lowest_gain(&mut g, &[[10.5, 4.0, 21.0, 8.2]], 0.5, 0.5);
        let g = g.to_luma8();
        for (x, y, p) in g.enumerate_pixels() {
            let inside = (5..11).contains(&x) && (2..5).contains(&y);
            assert_eq!(p.0[0], if inside { 0 } else { 90 }, "{x},{y}");
        }
    }

    /// Rotate and crop on real phone photos, as `ultra_hdr_live`: 7.5° and a crop, the files in
    /// `EYECANSEE_SAMPLES_OUT` to check with libultrahdr.
    #[test]
    #[ignore = "phone photos of your own: EYECANSEE_SAMPLES"]
    fn ultra_hdr_edit_live() {
        let dir = std::env::var("EYECANSEE_SAMPLES").expect("EYECANSEE_SAMPLES");
        let out_dir = std::env::var("EYECANSEE_SAMPLES_OUT").expect("EYECANSEE_SAMPLES_OUT");
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let b = std::fs::read(&path).unwrap();
            if !is(&b) {
                continue;
            }
            let mut img = crate::decode::decode_full(&b, "x.jpg").unwrap();
            let (w, h) = (img.width() as f32, img.height() as f32);
            let e = Edit { turn: Turn::default(), angle: 7.5, crop: crate::rotate::inside(w, h, 7.5, w / h), fill: Some([255; 3]) };
            e.apply(&mut img);
            let out = edited(&b, img, &[e], &[], None, crate::meta_strip::Keep::All, (None, true)).unwrap();
            assert!(is(&out), "{}", path.display());
            std::fs::write(std::path::Path::new(&out_dir).join(path.file_name().unwrap()), &out).unwrap();
        }
    }

    /// Real phone photos: `EYECANSEE_SAMPLES=<folder>` (never changed), the turned files in
    /// `EYECANSEE_SAMPLES_OUT`, to look at. Every Ultra HDR photo stays one, both pictures turned.
    #[test]
    #[ignore = "phone photos of your own: EYECANSEE_SAMPLES"]
    fn ultra_hdr_live() {
        let dir = std::env::var("EYECANSEE_SAMPLES").expect("EYECANSEE_SAMPLES");
        let out_dir = std::env::var("EYECANSEE_SAMPLES_OUT").expect("EYECANSEE_SAMPLES_OUT");
        let (mut n, mut lossless) = (0, 0);
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let b = std::fs::read(&path).unwrap();
            if !is(&b) {
                println!("not Ultra HDR: {}", path.display());
                continue;
            }
            let p = parts(&b).unwrap();
            let before = (image::load_from_memory(&b[..p.gain]).unwrap().dimensions(), image::load_from_memory(&b[p.gain..]).unwrap().dimensions());
            let (out, lossy) = turned(&b, Turn::default().then(transform::Op::Cw), None).unwrap().unwrap();
            let q = parts(&out).expect("still Ultra HDR");
            let photo = crate::decode::decode_full(&out[..q.gain], "x.jpg").unwrap().dimensions();
            let gain = image::load_from_memory(&out[q.gain..]).unwrap().dimensions();
            assert_eq!((photo, gain), ((before.0.1, before.0.0), (before.1.1, before.1.0)), "{}", path.display());
            n += 1;
            lossless += usize::from(!lossy);
            std::fs::write(std::path::Path::new(&out_dir).join(path.file_name().unwrap()), &out).unwrap();
        }
        println!("{n} Ultra HDR turned, {lossless} without encoding again");
    }
}
