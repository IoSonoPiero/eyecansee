//! EXIF metadata of the selected photo, for the panel below the grid, with `kamadak-exif` (pure
//! Rust: files also come from phones and servers). Reads JPEG, HEIC/AVIF, PNG, WebP, TIFF and the
//! RAW files built on TIFF. `exif_chunk` hands the same EXIF to Save in another format,
//! `fit_exif` makes it fit the pixels written (sizes, no old thumbnail).

use std::io::Cursor;
use std::ops::Range;

use exif::{Exif, In, Reader, Tag, Value};

/// Boxes of the panel: each one closes and reopens on its own.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Group {
    /// Name, size, date and pixels of the file: from the listing, not from its metadata.
    File,
    Camera,
    Shot,
    Image,
    Gps,
    /// What a person wrote about the photo in its XMP (`xmp_fields`), or its sidecar's (#24).
    Info,
    /// A CAD drawing's properties and title block (`cad_meta`), shown only for drawings.
    Drawing,
}

impl Group {
    pub const ALL: [Group; 7] = [Group::File, Group::Camera, Group::Shot, Group::Image, Group::Gps, Group::Info, Group::Drawing];

    /// Name in the settings and, with `meta-` in front, Fluent id of the title.
    pub fn key(self) -> &'static str {
        match self {
            Group::File => "file",
            Group::Camera => "camera",
            Group::Shot => "shot",
            Group::Image => "image",
            Group::Gps => "gps",
            Group::Info => "info",
            Group::Drawing => "drawing",
        }
    }
}

/// `Meta` as saved in the cache: the box by its key, the labels as text.
#[derive(serde::Serialize, serde::Deserialize)]
struct Stored {
    /// `STORED`: what an older version saved is read from the file again.
    #[serde(default)]
    version: u32,
    fields: Vec<(String, String, String)>,
    gps: Option<(f64, f64)>,
}

/// Raised when the panel learns to read something new: 1 = drone positions from the `.SRT`,
/// 2 = the Image box in one order (`IMAGE_ORDER`), 3 = the Description box from the XMP and the
/// sidecar of a RAW photo (#24), 4 = its caption from the EXIF and the IPTC too (`mwg`), 5 = the
/// author, copyright, keywords and date taken too, the texts cameras write shown, 6 = pixels,
/// altitude, speeds, bit rate and audio as numbers, their units added where they are shown
/// (audit 4.16), 7 = the exposure's seconds without their unit too (US), 8 = width and height of
/// the picture as it is shown (D238).
const STORED: u32 = 8;

/// The page of a TIFF and how many there are ("2/5", "1/1"), shown in the File box when more than one.
const PAGES: &str = "meta-pages";

/// Between the parts of a video's audio saved apart (codec, kHz, channels), put together with
/// their words where they are shown (`meta_panel`).
pub const APART: char = '\u{1}';

impl Meta {
    pub fn to_json(&self) -> String {
        let fields = self.fields.iter().map(|(g, l, v)| (g.key().to_string(), l.to_string(), v.clone())).collect();
        serde_json::to_string(&Stored { version: STORED, fields, gps: self.gps }).unwrap_or_default()
    }

    /// Of a TIFF, the page (from 0) these are the details of and how many it has (#439).
    pub fn page(&self) -> Option<(usize, usize)> {
        let (n, total) = self.fields.iter().find(|f| f.1 == PAGES)?.2.split_once('/')?;
        Some((n.parse::<usize>().ok()?.checked_sub(1)?, total.parse().ok()?))
    }

    pub fn set_page(&mut self, at: usize, total: usize) {
        self.fields.push((Group::File, PAGES, format!("{}/{total}", at + 1)));
    }

    /// Of a TIFF, read by a version that did not count its pages.
    pub fn tiff_not_counted(&self) -> bool {
        self.page().is_none() && self.fields.iter().any(|(_, label, value)| *label == "meta-format" && value == "TIFF")
    }

    /// `None` if it does not read back (saved by another version): it is read from the file again.
    /// So is one kept with a width or a height of 0, a video whose size was not found before
    /// `mpv::decoded_size` (0.79.0 and before).
    pub fn from_json(json: &str) -> Option<Meta> {
        let stored: Stored = serde_json::from_str(json).ok().filter(|s: &Stored| s.version == STORED)?;
        let mut fields = Vec::new();
        for (g, l, v) in stored.fields {
            let group = Group::ALL.into_iter().find(|x| x.key() == g)?;
            if matches!(l.as_str(), "meta-width" | "meta-height") && v == "0" {
                return None;
            }
            fields.push((group, intern(&l), v));
        }
        Some(Meta { fields, gps: stored.gps })
    }
}

/// The labels are Fluent ids, a few dozen in all, and the names a drawing gives its own (`=` in
/// front, `cad_meta`): each kept once for the whole session.
pub(crate) fn intern(s: &str) -> &'static str {
    static SEEN: std::sync::Mutex<std::collections::BTreeSet<&'static str>> = std::sync::Mutex::new(std::collections::BTreeSet::new());
    let mut seen = SEEN.lock().unwrap();
    match seen.get(s) {
        Some(&kept) => kept,
        None => {
            let kept: &'static str = Box::leak(s.into());
            seen.insert(kept);
            kept
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Meta {
    /// (box, Fluent id of the label, value with its unit). A value starting with `meta-` is itself
    /// a Fluent id (flash, colour space): kamadak-exif describes them only in English.
    /// Dates are ISO (`2026-10-09 17:48:35`, `2026-10-09`): the UI formats them.
    pub fields: Vec<(Group, &'static str, String)>,
    /// Latitude and longitude in decimal degrees (negative to the south and west).
    pub gps: Option<(f64, f64)>,
}

const FIELDS: &[(Group, Tag, &str)] = &[
    (Group::Camera, Tag::Make, "meta-make"),
    (Group::Camera, Tag::Model, "meta-model"),
    (Group::Camera, Tag::LensModel, "meta-lens"),
    (Group::Camera, Tag::Software, "meta-software"),
    (Group::Shot, Tag::DateTimeOriginal, "meta-taken"),
    (Group::Shot, Tag::ExposureTime, "meta-exposure"),
    (Group::Shot, Tag::FNumber, "meta-aperture"),
    (Group::Shot, Tag::PhotographicSensitivity, "meta-iso"),
    (Group::Shot, Tag::FocalLength, "meta-focal"),
    (Group::Shot, Tag::Flash, "meta-flash"),
    (Group::Image, Tag::PixelXDimension, "meta-width"),
    (Group::Image, Tag::PixelYDimension, "meta-height"),
    (Group::Image, Tag::ColorSpace, "meta-colorspace"),
    (Group::Gps, Tag::GPSAltitude, "meta-altitude"),
    (Group::Gps, Tag::GPSDateStamp, "meta-gps-date"),
];

/// The EXIF of any file the panel reads, rewritten as a standalone TIFF block for a converted copy:
/// the camera, shot and GPS fields (`exif_fields`), and the maker note when it can move
/// (`movable_maker_note`; never that of a RAW file, which `raw_meta` reads with `exif_fields`).
/// Without it if it would make the block too big for a JPEG. `None` without EXIF.
pub fn exif_chunk(bytes: &[u8]) -> Option<Vec<u8>> {
    let exif = lenient(|r| r.read_from_container(&mut Cursor::new(bytes)))?;
    with_maker_note(&exif)
}

/// The fields `keep_field` keeps and a maker note that can move, written as a TIFF block; without
/// the maker note when the block would not fit in a JPEG segment (64 KB).
fn with_maker_note(exif: &Exif) -> Option<Vec<u8>> {
    let fields: Vec<_> = exif.fields().filter(|f| keep_field(f) || movable_maker_note(f)).cloned().collect();
    let all = write_exif(&fields, exif.little_endian());
    if all.as_ref().is_none_or(|b| b.len() <= JPEG_EXIF_MAX) || !fields.iter().any(movable_maker_note) {
        return all;
    }
    let fields: Vec<_> = fields.into_iter().filter(|f| !movable_maker_note(f)).collect();
    write_exif(&fields, exif.little_endian())
}

/// The largest EXIF block a JPEG holds: one segment, less its length and "Exif\0\0".
pub(crate) const JPEG_EXIF_MAX: usize = 65533 - 6;

/// A maker note (the camera maker's own data) that stays right written at another place of a new
/// EXIF: its offsets count from its own start, or it has none. Recognised by how it begins, as
/// ExifTool does (`MakerNotes.pm`, those read with a base inside the maker note or as a block
/// without directory): Apple, Google (HDR+), Fujifilm, Nikon from the D1X on, Olympus and OM
/// System, Motorola, Sony Ericsson. The others (Canon, Sony, Samsung, Xiaomi, Panasonic, Pentax…)
/// count from the start of the original EXIF and would point at the wrong bytes: they stay out.
pub fn movable_maker_note(f: &exif::Field) -> bool {
    const STARTS: [&[u8]; 10] = [b"Apple iOS\0", b"HDRP\x02", b"HDRP\x03", b"FUJIFILM", b"Nikon\0\x02", b"OLYMPUS\0", b"OM SYSTEM\0", b"MOT\0", b"SEMC MS\0", b"GENERALE"];
    f.tag == Tag::MakerNote && f.ifd_num == In::PRIMARY && matches!(&f.value, Value::Undefined(v, _) if STARTS.iter().any(|s| v.starts_with(s)))
}

/// The EXIF of a JPEG XL file, from its "Exif" box (a 4-byte offset, then TIFF data), as
/// `exif_chunk` gives it. `None` for a bare codestream, which has no place for it.
pub fn jxl_exif(bytes: &[u8]) -> Option<Vec<u8>> {
    with_maker_note(&jxl_exif_read(bytes)?)
}

/// Whether the "Exif" box of a JPEG XL can be read, though it may hold no field a copy keeps.
pub(crate) fn jxl_exif_reads(bytes: &[u8]) -> bool {
    jxl_exif_read(bytes).is_some()
}

fn jxl_exif_read(bytes: &[u8]) -> Option<Exif> {
    let data = jxl_box(bytes, b"Exif")?;
    let at = u32::from_be_bytes(data.get(..4)?.try_into().ok()?) as usize;
    let tiff = data.get(4usize.checked_add(at)?..)?;
    lenient(|r| r.read_raw(tiff.to_vec()))
}

/// The XMP of a JPEG XL file, from its "xml " box.
pub fn jxl_xmp(bytes: &[u8]) -> Option<Vec<u8>> {
    jxl_box(bytes, b"xml ")
}

/// The largest metadata box of a JPEG XL taken once decompressed: a box that would unpack into
/// more is left out.
const JXL_BOX_MAX: u64 = 16 << 20;

/// The content of the first box of a `kind` of a JPEG XL file, whole or compressed with Brotli in
/// a "brob" box, as libjxl's `cjxl` writes the EXIF and the XMP. Only the box headers are read:
/// the panel has the boxes but not the coded pixels (`meta_read`).
fn jxl_box(bytes: &[u8], kind: &[u8; 4]) -> Option<Vec<u8>> {
    use std::io::Read;
    if !bytes.starts_with(b"\0\0\0\x0CJXL ") {
        return None;
    }
    let be32 = |b: &[u8]| u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize;
    let mut i = 0;
    while let Some(head) = bytes.get(i..i + 8) {
        let (len, start) = match be32(head) {
            0 => (bytes.len() - i, i + 8),
            1 => (u64::from_be_bytes(bytes.get(i + 8..i + 16)?.try_into().ok()?) as usize, i + 16),
            n => (n, i + 8),
        };
        if len < start - i {
            return None;
        }
        let data = || bytes.get(start..i.checked_add(len)?);
        if &head[4..] == kind {
            return data().map(<[u8]>::to_vec);
        }
        if &head[4..] == b"brob" && data()?.get(..4) == Some(kind) {
            let mut out = Vec::new();
            brotli_decompressor::Decompressor::new(&data()?[4..], 4096).take(JXL_BOX_MAX + 1).read_to_end(&mut out).ok()?;
            return (out.len() as u64 <= JXL_BOX_MAX).then_some(out);
        }
        i = i.checked_add(len)?;
    }
    None
}

/// The EXIF fields of a file worth keeping in a converted copy, and the byte order. Left out: the
/// tags that describe the original's own image data (strips, sensor layout, DNG tags of a RAW) and
/// the maker note, whose offsets may point into the original file (RAW files go without it, as
/// Adobe's converters do; `exif_chunk` adds one that can move, for the other files).
pub fn exif_fields(bytes: &[u8]) -> Option<(Vec<exif::Field>, bool)> {
    let exif = lenient(|r| r.read_from_container(&mut Cursor::new(bytes)))?;
    Some((exif.fields().filter(|f| keep_field(f)).cloned().collect(), exif.little_endian()))
}

/// The EXIF that `read` gives a reader, with the fields that can be read when a part of it is not valid
/// (issue #68: a "next" link where none is expected made kamadak-exif reject a whole JPEG's EXIF,
/// GPS included). `None` if nothing can be read.
pub(crate) fn lenient(read: impl FnOnce(&Reader) -> Result<Exif, exif::Error>) -> Option<Exif> {
    let mut reader = Reader::new();
    reader.continue_on_error(true);
    read(&reader).or_else(|e| e.distill_partial_result(|_| {})).ok()
}

/// A field `exif_fields` keeps.
pub fn keep_field(f: &exif::Field) -> bool {
    use exif::Context;
    const TIFF: &[Tag] = &[
        Tag::Make,
        Tag::Model,
        Tag::Software,
        Tag::DateTime,
        Tag::Artist,
        Tag::Copyright,
        Tag::ImageDescription,
        Tag::Orientation,
        Tag::XResolution,
        Tag::YResolution,
        Tag::ResolutionUnit,
        // HostComputer: the phone or computer that made the photo ("iPhone 13 mini").
        Tag(exif::Context::Tiff, 0x013C),
        // Rating and RatingPercent (Microsoft): the stars given to the photo.
        Tag(exif::Context::Tiff, 0x4746),
        Tag(exif::Context::Tiff, 0x4749),
    ];
    // A broken entry (type 0 in a Samsung NX3000 file) would stop the whole block from being written.
    !matches!(f.value, exif::Value::Unknown(..))
        && f.ifd_num == In::PRIMARY
        && match f.tag.context() {
            Context::Tiff => TIFF.contains(&f.tag),
            // Only EXIF tags: a Mamiya ZD has SubfileType (0x00FE) in its EXIF directory.
            Context::Exif => f.tag != Tag::MakerNote && f.tag.number() >= 0x8000,
            Context::Gps => true,
            _ => false,
        }
}

/// The EXIF `t` written again from its fields alone, for a picture the editor changed: no byte that
/// no field lists (thumbnails, broken directories), no maker note, which may hold a preview, and of
/// the EXIF and GPS directories only the tags of the standard. With the title, comment, author,
/// keywords and subject typed in Windows (XPTitle to XPSubject). A text that holds data goes
/// (`texts::holds_data`). `None` if nothing can be read.
pub fn exif_of_fields(t: &[u8]) -> Option<Vec<u8>> {
    use exif::Context;
    let exif = lenient(|r| r.read_raw(t.to_vec()))?;
    let known = |f: &exif::Field| match f.tag {
        Tag(Context::Tiff, 0x9C9B..=0x9C9F) => f.ifd_num == In::PRIMARY,
        Tag(context, _) => keep_field(f) && (context == Context::Tiff || f.tag.description().is_some()),
    };
    let data = |f: &exif::Field| match &f.value {
        exif::Value::Ascii(v) => v.iter().any(|t| crate::encode::texts::holds_data(t)),
        exif::Value::Undefined(v, _) | exif::Value::Byte(v) => crate::encode::texts::holds_data(v),
        _ => false,
    };
    write_exif(&exif.fields().filter(|f| known(f) && !data(f)).cloned().collect::<Vec<_>>(), exif.little_endian())
}

/// `fields` as a TIFF block; `None` without fields. A field that cannot be written on its own is
/// left out rather than losing them all.
pub fn write_exif(fields: &[exif::Field], little: bool) -> Option<Vec<u8>> {
    let write = |fields: &[&exif::Field]| {
        let mut writer = exif::experimental::Writer::new();
        for f in fields {
            writer.push_field(f);
        }
        let mut out = Cursor::new(Vec::new());
        (!fields.is_empty() && writer.write(&mut out, little).is_ok()).then(|| out.into_inner())
    };
    let all: Vec<_> = fields.iter().collect();
    write(&all).or_else(|| write(&all.into_iter().filter(|f| write(&[f]).is_some()).collect::<Vec<_>>()))
}

/// The EXIF (TIFF data, as `exif_chunk`) of a file being written, made to fit its pixels: the
/// sizes (ImageWidth/Length, PixelX/YDimension) set to `w` × `h` and the thumbnail taken out,
/// with its bytes zeroed: it showed the original, the part cropped away included (only a JPEG or a single
/// strip, and not what is of something else there: said wrong, it took the position or the maker note with
/// it, RILDUB R35.1). In place, so the offsets of everything else (the MakerNote too) stay right. A broken EXIF is left as it is.
pub fn fit_exif(t: &mut [u8], w: u32, h: u32) {
    let Some(little) = crate::binary::tiff_order(t) else { return };
    let u16_at = |t: &[u8], i: usize| crate::binary::u16_at(t, i, little);
    let u32_at = |t: &[u8], i: usize| crate::binary::u32_at(t, i, little).map(|v| v as usize);
    let put = |t: &mut [u8], i: usize, b: [u8; 4]| {
        if let Some(d) = t.get_mut(i..i + 4) {
            d.copy_from_slice(&b);
        }
    };
    let long = |v: u32| crate::binary::long(v, little);
    // Entries of the directory at `at` (tag, start of the entry), and where its "next" offset is.
    let entries = |t: &[u8], at: usize| {
        let n = u16_at(t, at)? as usize;
        let next = at + 2 + 12 * n;
        t.get(next..next + 4)?;
        Some(((0..n).filter_map(|k| Some((u16_at(t, at + 2 + 12 * k)?, at + 2 + 12 * k))).collect::<Vec<_>>(), next))
    };
    // A size of one value, written as a LONG (SHORT or LONG are both allowed).
    let set = |t: &mut [u8], e: usize, v: u32| {
        if u32_at(t, e + 4) == Some(1) {
            t[e + 2..e + 4].copy_from_slice(if little { &[4, 0] } else { &[0, 4] });
            put(t, e + 8, long(v));
        }
    };
    let Some(ifd0) = u32_at(t, 4) else { return };
    let Some((tags, next)) = entries(t, ifd0) else { return };
    for (tag, e) in tags {
        match tag {
            0x0100 => set(t, e, w),
            0x0101 => set(t, e, h),
            0x8769 => {
                let Some((exif, _)) = u32_at(t, e + 8).and_then(|at| entries(t, at)) else { continue };
                for (tag, e) in exif {
                    match tag {
                        0xA002 => set(t, e, w),
                        0xA003 => set(t, e, h),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    // IFD1, the thumbnail: its picture (JPEG, or one strip) and the directory zeroed, unlinked.
    let Some(ifd1) = u32_at(t, next).filter(|&at| at != 0) else { return };
    let mut used = used(t);
    // A value that starts there: the directory was written without the place of the next one.
    if used.as_ref().is_some_and(|u| u.iter().skip(1).any(|r| (next..next + 4).contains(&r.start))) {
        return;
    }
    let free = |used: &Option<Vec<Range<usize>>>, part: &Range<usize>, len: usize| part.start >= 8 && part.end <= len && used.as_ref().is_some_and(|u| !u.iter().any(|r| r.start < part.end && part.start < r.end));
    if let Some((tags, end)) = entries(t, ifd1) {
        let dir = ifd1..end + 4;
        let alone = free(&used, &dir, t.len());
        used.iter_mut().for_each(|u| u.push(dir.clone()));
        // A single value, SHORT or LONG (strips can be either). With several strips the value is
        // the place of a table, not a strip: nothing is blanked (#219).
        let value = |t: &[u8], tag| {
            let &(_, e) = tags.iter().find(|&&(x, _)| x == tag)?;
            if u32_at(t, e + 4)? != 1 {
                return None;
            }
            if u16_at(t, e + 2)? == 3 { u16_at(t, e + 8).map(usize::from) } else { u32_at(t, e + 8) }
        };
        for (start, len) in [(0x0201, 0x0202), (0x0111, 0x0117)] {
            if let (Some(s), Some(l)) = (value(t, start), value(t, len)) {
                blank(t, s..s.saturating_add(l), used.as_deref());
            }
        }
        if alone {
            t[dir].fill(0);
        }
    }
    put(t, next, [0; 4]);
}

/// An EXIF made to fit a JPEG segment (#217), changed only when it is too large: first without
/// the bytes of the thumbnail `fit_exif` unlinked, when they are at its end (`without_tail`: nothing
/// moves, the fields read back the same); then written again (`with_maker_note`), without the thumbnail,
/// with a maker note that can move and, if still too large, without it. `None` when it does not
/// fit even so: the JPEG goes without it, and says so (`encoders::LeftOut`).
pub fn fit_jpeg_exif(t: Vec<u8>) -> Option<Vec<u8>> {
    if t.len() <= JPEG_EXIF_MAX {
        return Some(t);
    }
    let t = without_tail(t);
    if t.len() <= JPEG_EXIF_MAX {
        return Some(t);
    }
    with_maker_note(&lenient(|r| r.read_raw(t))?).filter(|e| e.len() <= JPEG_EXIF_MAX)
}

/// The EXIF without what follows its directories and their values (`used_end`): the bytes of
/// the thumbnail `fit_exif` unlinked, when they are at its end. Only when the fields read back
/// the same; otherwise as it was.
pub fn without_tail(t: Vec<u8>) -> Vec<u8> {
    let read = |t: &[u8]| lenient(|r| r.read_raw(t.to_vec()));
    let fields = |e: &Exif| e.fields().map(|f| format!("{:?} {:?} {:?}", f.tag, f.ifd_num, f.value)).collect::<Vec<_>>();
    let Some(end) = used_end(&t).filter(|&end| end < t.len()) else { return t };
    match (read(&t), read(&t[..end])) {
        (Some(before), Some(after)) if fields(&after) == fields(&before) => t[..end].to_vec(),
        _ => t,
    }
}

/// What of `part` is in the EXIF `t` and of no data `used` there, zeroed. When those cannot be told (a value of a
/// kind not known), only a JPEG whole from its first byte to its last, which is nothing else.
fn blank(t: &mut [u8], part: Range<usize>, used: Option<&[Range<usize>]>) {
    let Some(used) = used else {
        let end = |p: &[u8]| p.iter().rposition(|&b| b != 0).map_or(0, |last| last + 1);
        if let Some(p) = t.get_mut(part).filter(|p| p.starts_with(&[0xFF, 0xD8]) && p[..end(p)].ends_with(&[0xFF, 0xD9])) {
            p.fill(0);
        }
        return;
    };
    let (mut at, end, mut used) = (part.start.max(8), part.end.min(t.len()), used.to_vec());
    used.sort_unstable_by_key(|r| r.start);
    for r in used {
        if at < r.start.min(end) {
            t[at..r.start.min(end)].fill(0);
        }
        at = at.max(r.end);
    }
    if at < end {
        t[at..end].fill(0);
    }
}

/// Where the data of an EXIF end (`used`). `None` when it cannot be told, or a thumbnail is still linked
/// (its data are not values).
fn used_end(t: &[u8]) -> Option<usize> {
    let used = used(t)?;
    let next = used.first()?.end - 4;
    if t.get(next..next + 4)? != [0; 4] {
        return None;
    }
    used.iter().map(|r| r.end).max().filter(|&end| end <= t.len())
}

/// Where the data of an EXIF are: its directories (the main one first, EXIF, GPS, interoperability) and
/// their values, which can be said to go past its end; not the thumbnail. `None` when it cannot be told.
fn used(t: &[u8]) -> Option<Vec<Range<usize>>> {
    let little = crate::binary::tiff_order(t)?;
    let u16_at = |i: usize| crate::binary::u16_at(t, i, little);
    let u32_at = |i: usize| crate::binary::u32_at(t, i, little).map(|v| v as usize);
    let ifd0 = u32_at(4)?;
    let (mut used, mut todo, mut seen) = (Vec::new(), vec![ifd0], Vec::new());
    while let Some(at) = todo.pop() {
        // A directory named twice (a loop) or too many: not an EXIF to cut.
        if seen.contains(&at) || seen.len() > 8 {
            return None;
        }
        seen.push(at);
        let n = u16_at(at)? as usize;
        used.push(at..at + 6 + 12 * n);
        for e in (0..n).map(|k| at + 2 + 12 * k) {
            let len = crate::binary::type_size(u16_at(e + 2)?)?.checked_mul(u32_at(e + 4)?)?;
            if len > 4 {
                let value = u32_at(e + 8)?;
                used.push(value..value.checked_add(len)?);
            }
            match u16_at(e)? {
                0x8769 | 0x8825 | 0xA005 => todo.push(u32_at(e + 8)?),
                // Directories of pictures inside, not followed here.
                0x014A => return None,
                _ => {}
            }
        }
    }
    Some(used)
}

/// The panel for an image: its EXIF if any, and always what the header says (format, size,
/// colour). `None` only when neither can be read. For a DWG or DXF drawing its properties and
/// title block (`cad_meta`). The panel itself reads `read_file_with`.
#[cfg(test)]
pub fn read_file(bytes: &[u8], name: &str) -> Option<Meta> {
    if crate::cad_convert::can_convert(name) {
        return crate::cad_meta::meta(bytes, name);
    }
    with_header(read(bytes), bytes, name)
}

/// `meta` (the EXIF's) with what the header of the file says. Width and height are those of the
/// picture as it is shown, as under its thumbnail and in the status bar (D238): the header's, and
/// the EXIF's only without one (a program that changed the picture may have left the old ones).
fn with_header(mut meta: Option<Meta>, bytes: &[u8], name: &str) -> Option<Meta> {
    let header = crate::decode::header_shown(bytes, name);
    if meta.is_none() && header.is_none() {
        return None;
    }
    let meta_ref = meta.get_or_insert_default();
    if let Some(crate::decode::Header { format, size: [w, h], color }) = header {
        meta_ref.fields.retain(|(_, l, _)| !matches!(*l, "meta-width" | "meta-height"));
        let mut add = vec![(Group::Image, "meta-format", format), (Group::Image, "meta-width", w.to_string()), (Group::Image, "meta-height", h.to_string())];
        if let Some(c) = color {
            add.push((Group::Image, "meta-color", color_kind(&c).to_string()));
            add.push((Group::Image, "meta-depth", format!("{} bit", c.bits)));
        }
        meta_ref.fields.splice(0..0, add);
    }
    if let Some(m) = &mut meta {
        order_image(&mut m.fields);
    }
    meta
}

/// As `read_file`, with the Description box (`xmp_fields`) from the XMP inside the file and its
/// `sidecar` (#24): a RAW photo's instead of it, as in Lightroom; another photo's added to it,
/// its values first, as in digiKam (`xmp::with_sidecar`). Description, author, copyright,
/// keywords and date taken from the file's EXIF, IPTC and XMP together (`mwg`), unless the sidecar
/// has them: as its other fields, they count.
pub fn read_file_with(bytes: &[u8], name: &str, sidecar: Option<&crate::sidecar::Sidecar>) -> Option<Meta> {
    let exif = parse(bytes);
    let mut meta = if crate::cad_convert::can_convert(name) { crate::cad_meta::meta(bytes, name) } else { with_header(exif.as_ref().map(from_exif), bytes, name) };
    // A JPEG's with its extended part (packet scanning would find only one of the two).
    let inside = crate::meta_write::jpeg_xmp_whole(bytes).or_else(|| jxl_xmp(bytes)).or_else(|| crate::raw_meta::xmp(bytes));
    let own = inside.as_deref().map(crate::xmp_fields::read).unwrap_or_default();
    let found = crate::mwg::reconcile(&crate::mwg::exif_text(exif.as_ref()), crate::mwg::photoshop_block(bytes).as_deref(), &own);
    let mut fields = match sidecar {
        Some(s) if crate::decode::is_raw(name) => crate::xmp_fields::read(&s.xmp),
        Some(s) => crate::xmp_fields::read(&crate::xmp::with_sidecar(inside.as_deref(), &s.xmp)),
        None => own,
    };
    if let Some(s) = sidecar {
        crate::mwg::sidecar_only(&mut fields, &crate::xmp_fields::read(&s.xmp));
    }
    let taken = crate::mwg::apply(found, &mut fields, sidecar.is_some());
    if meta.is_some() || taken.is_some() {
        crate::mwg::set_taken(meta.get_or_insert_default(), taken);
    }
    if !fields.is_empty() || sidecar.is_some() {
        crate::xmp_fields::add_to(meta.get_or_insert_default(), &fields, sidecar.map(|s| s.name.as_str()));
    }
    meta
}

/// When a photo was taken, from its EXIF, IPTC and XMP as the panel reads it (`mwg`), without a
/// sidecar: for the details under its thumbnail.
pub fn taken(bytes: &[u8]) -> Option<String> {
    let own = jxl_xmp(bytes).or_else(|| crate::raw_meta::xmp(bytes)).map(|x| crate::xmp_fields::read(&x)).unwrap_or_default();
    crate::mwg::reconcile(&crate::mwg::exif_text(parse(bytes).as_ref()), crate::mwg::photoshop_block(bytes).as_deref(), &own).taken
}

/// The rows of the Image box, in this order whatever the format; the others after them as they
/// came. A CR2 had its EXIF width and height after the colour, a DNG before it.
const IMAGE_ORDER: &[&str] = &["meta-format", "meta-width", "meta-height", "meta-color", "meta-depth", "meta-colorspace"];

/// The Image box in `IMAGE_ORDER`; the other boxes stay as they are.
fn order_image(fields: &mut [(Group, &'static str, String)]) {
    let at: Vec<usize> = (0..fields.len()).filter(|&i| fields[i].0 == Group::Image).collect();
    let mut image: Vec<_> = at.iter().map(|&i| fields[i].clone()).collect();
    image.sort_by_key(|(_, label, _)| IMAGE_ORDER.iter().position(|l| l == label).unwrap_or(IMAGE_ORDER.len()));
    for (i, f) in at.into_iter().zip(image) {
        fields[i] = f;
    }
}

/// Fluent id of the colour model.
fn color_kind(c: &crate::decode::Color) -> &'static str {
    match (c.rgb, c.alpha) {
        (true, false) => "meta-color-rgb",
        (true, true) => "meta-color-rgba",
        (false, false) => "meta-color-gray",
        (false, true) => "meta-color-graya",
    }
}

/// `None` if the file has no EXIF (or it cannot be read). The panel reads `read_file_with`.
#[cfg(test)]
pub fn read(bytes: &[u8]) -> Option<Meta> {
    parse(bytes).map(|exif| from_exif(&exif))
}

/// The EXIF of a file; `None` if it has none (or it cannot be read).
fn parse(bytes: &[u8]) -> Option<Exif> {
    match lenient(|r| r.read_from_container(&mut Cursor::new(bytes))) {
        Some(exif) => Some(exif),
        // JPEG XL, and RAW files not built on TIFF: their EXIF as Convert reads it.
        None => {
            let raw = jxl_exif(bytes).or_else(|| crate::raw_meta::exif(bytes))?;
            lenient(|r| r.read_raw(raw))
        }
    }
}

/// The panel's fields of an EXIF. Its width and height are those stored: swapped when its
/// orientation turns the picture by a quarter.
fn from_exif(exif: &Exif) -> Meta {
    let mut meta = Meta::default();
    let turned = exif.get_field(Tag::Orientation, In::PRIMARY).and_then(|f| f.value.get_uint(0)).is_some_and(|o| (5..=8).contains(&o));
    for &(group, tag, label) in FIELDS {
        let tag = match tag {
            Tag::PixelXDimension if turned => Tag::PixelYDimension,
            Tag::PixelYDimension if turned => Tag::PixelXDimension,
            _ => tag,
        };
        if let Some(f) = exif.get_field(tag, In::PRIMARY) {
            let value = value(exif, f);
            if !value.is_empty() {
                meta.fields.push((group, label, value));
            }
        }
    }
    let lat = coord(exif, Tag::GPSLatitude, Tag::GPSLatitudeRef, 'S');
    let lon = coord(exif, Tag::GPSLongitude, Tag::GPSLongitudeRef, 'W');
    meta.gps = lat.zip(lon);
    meta
}

/// Readable value. Texts: only the non-empty parts, without quotes (the POCO X7 Pro writes
/// "MediaTek Camera Application" followed by empty strings). Exposure as 1/33 (kamadak-exif
/// would write 1/33.31450619539877 s), its unit added where it is shown (`meta_panel`).
fn value(exif: &Exif, f: &exif::Field) -> String {
    match (&f.value, f.tag) {
        // EXIF writes dates as 2026:10:09 17:48:35.
        (Value::Ascii(parts), Tag::DateTimeOriginal | Tag::GPSDateStamp) => {
            let s = parts.first().map(|p| String::from_utf8_lossy(p).trim().to_string()).unwrap_or_default();
            s.char_indices().map(|(i, c)| if i < 10 && c == ':' { '-' } else { c }).collect()
        }
        (Value::Ascii(parts), _) => parts
            .iter()
            .map(|p| String::from_utf8_lossy(p).trim().to_string())
            .filter(|p| !p.is_empty())
            .collect::<Vec<_>>()
            .join(", "),
        (Value::Rational(v), Tag::ExposureTime) if !v.is_empty() => {
            let secs = v[0].to_f64();
            if secs > 0.0 && secs < 1.0 { format!("1/{:.0}", 1.0 / secs) } else { format!("{secs}") }
        }
        (_, Tag::Flash) => {
            let fired = f.value.get_uint(0).is_some_and(|v| v & 1 == 1);
            (if fired { "meta-flash-yes" } else { "meta-flash-no" }).to_string()
        }
        (_, Tag::ColorSpace) => match f.value.get_uint(0) {
            Some(1) => "sRGB".to_string(),
            _ => "meta-color-uncalibrated".to_string(),
        },
        (_, Tag::PixelXDimension | Tag::PixelYDimension) => f.display_value().to_string(),
        (Value::Rational(v), Tag::GPSAltitude) if !v.is_empty() => {
            // Reference 1 = below sea level.
            let below = exif.get_field(Tag::GPSAltitudeRef, In::PRIMARY).and_then(|r| r.value.get_uint(0)) == Some(1);
            format!("{:.0}", if below { -v[0].to_f64() } else { v[0].to_f64() })
        }
        // Another type than the standard's: the number, without the library's words.
        (_, Tag::GPSAltitude) => f.display_value().to_string(),
        _ => f.display_value().with_unit(exif).to_string(),
    }
}

/// Degrees, minutes and seconds to decimal degrees; the reference (N/S, E/W) gives the sign. `None`
/// for what is not a number (a fraction over zero) or not on the Earth (audit N15.d4).
fn coord(exif: &Exif, tag: Tag, reference: Tag, negative: char) -> Option<f64> {
    let Value::Rational(ref v) = exif.get_field(tag, In::PRIMARY)?.value else { return None };
    let part = |i: usize, div: f64| v.get(i).map_or(0.0, |r| r.to_f64() / div);
    let degrees = v.first()?.to_f64() + part(1, 60.0) + part(2, 3600.0);
    let south_west = exif.get_field(reference, In::PRIMARY).is_some_and(|f| f.display_value().to_string().contains(negative));
    let most = if tag == Tag::GPSLatitude { 90.0 } else { 180.0 };
    (degrees <= most).then_some(if south_west { -degrees } else { degrees })
}

/// The panel's boxes for a video (`mpv::info`); `size` of the file gives the bit rate.
pub fn from_video(info: &crate::mpv::Info, size: u64) -> Meta {
    let tag = |keys: &[&str]| keys.iter().find_map(|k| info.tags.iter().find(|(t, _)| t == k).map(|(_, v)| v.clone()));
    let mut meta = Meta::default();
    let mut add = |g, label, value: Option<String>| {
        if let Some(v) = value {
            meta.fields.push((g, label, v));
        }
    };
    add(Group::Camera, "meta-make", tag(&["com.android.manufacturer", "com.apple.quicktime.make", "make"]));
    add(Group::Camera, "meta-model", tag(&["com.android.model", "com.apple.quicktime.model", "model"]));
    let android = tag(&["com.android.version"]).map(|v| format!("Android {v}"));
    add(Group::Camera, "meta-software", android.or_else(|| tag(&["com.apple.quicktime.software", "encoder"])));
    add(Group::Shot, "meta-taken", tag(&["creation_time", "date_recorded"]).and_then(|t| local_time(&t)));
    add(Group::Shot, "meta-duration", info.duration.map(crate::mpv::clock));
    if let Some((codec, [w, h], rotation, fps)) = &info.video {
        let (w, h) = if rotation % 180 == 90 { (h, w) } else { (w, h) };
        add(Group::Shot, "meta-fps", fps.map(trimmed));
        // Not known (`mpv::Info::video`): no size, never "0 × 0".
        let known = *w > 0 && *h > 0;
        add(Group::Image, "meta-width", known.then(|| w.to_string()));
        add(Group::Image, "meta-height", known.then(|| h.to_string()));
        add(Group::Image, "meta-video-codec", Some(codec_name(codec)));
    }
    if let Some((codec, rate, channels)) = &info.audio {
        let rate = rate.map(|r| trimmed(r as f64 / 1000.0)).unwrap_or_default();
        let channels = channels.map(|n| n.to_string()).unwrap_or_default();
        add(Group::Image, "meta-audio", Some(format!("{}{APART}{rate}{APART}{channels}", codec_name(codec))));
    }
    add(Group::Image, "meta-bitrate", info.duration.filter(|d| *d > 0.0).map(|d| trimmed(size as f64 * 8.0 / d / 1e6)));
    // Written by Convert and resize from a dashcam's track (`video_read::track_tags`).
    add(Group::Gps, "meta-speed-avg", tag(&["speed_average_kmh"]));
    add(Group::Gps, "meta-speed-max", tag(&["speed_top_kmh"]));
    if let Some((lat, lon, alt)) = tag(&["location", "com.apple.quicktime.location.ISO6709"]).as_deref().and_then(iso6709) {
        meta.gps = Some((lat, lon));
        if let Some(alt) = alt {
            meta.fields.push((Group::Gps, "meta-altitude", format!("{alt:.0}")));
        }
    }
    meta
}

/// When a video starts, in Unix seconds, from its `creation_time` tag.
pub fn video_start(info: &crate::mpv::Info) -> Option<i64> {
    let t = &info.tags.iter().find(|(k, _)| *k == "creation_time" || *k == "date_recorded")?.1;
    Some(first(t).parse::<jiff::Timestamp>().ok()?.as_second())
}

/// A dashcam's track during the video (`gps_track`): where it started, altitude, speeds. Only
/// where the file itself has no location.
pub fn add_track(meta: &mut Meta, points: &[crate::gps_track::Point]) {
    let Some(&(_, lat, lon, alt)) = points.first() else { return };
    if meta.gps.is_some() {
        return;
    }
    meta.gps = Some((lat, lon));
    meta.fields.push((Group::Gps, "meta-altitude", format!("{alt:.0}")));
    if let Some((avg, top)) = crate::gps_track::speeds(points) {
        meta.fields.push((Group::Gps, "meta-speed-avg", format!("{avg:.0}")));
        meta.fields.push((Group::Gps, "meta-speed-max", format!("{top:.0}")));
    }
}

/// Two decimals at most, none if round: 29.97, 48, 21.1.
fn trimmed(v: f64) -> String {
    let s = format!("{v:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn codec_name(codec: &str) -> String {
    match codec {
        "h264" => "H.264 (AVC)".into(),
        "hevc" => "H.265 (HEVC)".into(),
        "av1" => "AV1".into(),
        "vp8" | "vp9" | "aac" | "opus" | "flac" | "mp3" => codec.to_uppercase(),
        "mpeg4" => "MPEG-4".into(),
        "mjpeg" => "Motion JPEG".into(),
        "pcm_s16le" | "pcm_s24le" | "pcm_s16be" => "PCM".into(),
        other => other.to_string(),
    }
}

/// `creation_time` (UTC, "2026-01-01T12:00:00.000000Z") in local time, as the panel wants it;
/// none for the zero dates some cameras write.
fn local_time(t: &str) -> Option<String> {
    let ts: jiff::Timestamp = first(t).parse().ok()?;
    let local = ts.to_zoned_datetime(jiff::tz::TimeZone::system());
    (local.year() >= 1990).then(|| local.strftime("%Y-%m-%d %H:%M:%S").to_string())
}

/// A tag written twice in an MP4 (the standard atom and the `keys` one, as FFmpeg 9 writes
/// `creation_time` with `use_metadata_tags`) is read back as "a;b": the first value.
pub fn first(t: &str) -> &str {
    t.split(';').next().unwrap_or(t).trim()
}

/// ISO 6709 as phones write it: "+12.3000+067.8000/", with the altitude "+12.3000+067.8000+123.5/".
pub(crate) fn iso6709(s: &str) -> Option<(f64, f64, Option<f64>)> {
    use crate::gps_track::on_earth;
    let s = s.trim().trim_end_matches('/');
    let mut parts = Vec::new();
    let mut start = 0;
    for (i, c) in s.char_indices().skip(1) {
        if c == '+' || c == '-' {
            parts.push(&s[start..i]);
            start = i;
        }
    }
    parts.push(&s[start..]);
    let n: Vec<f64> = parts.iter().map(|p| p.parse()).collect::<Result<_, _>>().ok()?;
    match n[..] {
        [lat, lon] if on_earth(lat, lon) => Some((lat, lon, None)),
        [lat, lon, alt] if on_earth(lat, lon) => Some((lat, lon, Some(alt).filter(|a| a.is_finite()))),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use exif::experimental::Writer;
    use exif::{Field, In, Rational, Tag, Value};
    use super::{from_video, iso6709, local_time, read_file, trimmed};

    fn field(tag: Tag, value: Value) -> Field {
        Field { tag, ifd_num: In::PRIMARY, value }
    }

    #[test]
    fn camera_and_gps() {
        // All made up: no such camera, time or place. An exposure and an altitude that are not whole,
        // as phones write them, and a text with empty ones after it.
        let fields = [
            field(Tag::Make, Value::Ascii(vec![b"Made-up make".to_vec()])),
            field(Tag::Model, Value::Ascii(vec![b"Made-up model".to_vec()])),
            field(Tag::Software, Value::Ascii(vec![b"Made-up program".to_vec(), vec![], vec![]])),
            field(Tag::ExposureTime, Value::Rational(vec![(1_000_000, 33_333_333).into()])),
            field(Tag::Flash, Value::Short(vec![16])),
            field(Tag::DateTimeOriginal, Value::Ascii(vec![b"2001:02:03 04:05:06".to_vec()])),
            field(Tag::GPSAltitude, Value::Rational(vec![(979999, 10000).into()])),
            field(Tag::GPSLatitudeRef, Value::Ascii(vec![b"N".to_vec()])),
            field(Tag::GPSLatitude, Value::Rational(vec![(10, 1).into(), (30, 1).into(), Rational::from((0, 1))])),
            field(Tag::GPSLongitudeRef, Value::Ascii(vec![b"W".to_vec()])),
            field(Tag::GPSLongitude, Value::Rational(vec![(20, 1).into(), (15, 1).into(), Rational::from((36, 1))])),
        ];
        let mut writer = Writer::new();
        for f in &fields {
            writer.push_field(f);
        }
        let mut tiff = std::io::Cursor::new(Vec::new());
        writer.write(&mut tiff, false).unwrap();

        let meta = super::read(tiff.get_ref()).unwrap();
        let get = |id| meta.fields.iter().find(|(_, l, _)| *l == id).map(|(_, _, v)| v.as_str());
        assert_eq!(get("meta-make"), Some("Made-up make"));
        assert_eq!(get("meta-model"), Some("Made-up model"));
        assert_eq!(get("meta-software"), Some("Made-up program"));
        assert_eq!(get("meta-exposure"), Some("1/33"));
        assert_eq!(get("meta-flash"), Some("meta-flash-no"));
        assert_eq!(get("meta-taken"), Some("2001-02-03 04:05:06"));
        assert_eq!(get("meta-altitude"), Some("98"));
        let (lat, lon) = meta.gps.unwrap();
        assert!((lat - 10.5).abs() < 1e-9);
        assert!((lon + 20.26).abs() < 1e-9);
        assert_eq!(super::read(b"not an image"), None);
    }

    /// An EXIF whose Exif directory has a "next" link, which kamadak-exif rejects as a whole
    /// (issue #68): the panel and a converted copy keep the fields that can be read.
    #[test]
    fn exif_with_an_invalid_part() {
        let mut tiff = b"MM\0\x2a\0\0\0\x08".to_vec();
        // IFD0: Make "Abc", the Exif directory at 38, no next directory.
        tiff.extend(b"\0\x02\x01\x0f\0\x02\0\0\0\x04Abc\0\x87\x69\0\x04\0\0\0\x01\0\0\0\x26\0\0\0\0");
        // Exif directory: ExifVersion, then a next directory where none is expected.
        tiff.extend(b"\0\x01\x90\x00\0\x07\0\0\0\x040231\0\0\0\x01");
        assert!(exif::Reader::new().read_raw(tiff.clone()).is_err(), "rejected without continue_on_error");
        let meta = super::read(&tiff).expect("the fields that can be read");
        assert!(meta.fields.iter().any(|(_, l, v)| *l == "meta-make" && v == "Abc"));
        let (fields, _) = super::exif_fields(&tiff).unwrap();
        assert!(fields.iter().any(|f| f.tag == Tag::Make));
    }

    // `notes/test-files` is the developer's private collection: the tests that read it are left out on
    // purpose (`#[ignore]`). The public zips of the `test-files` release hold other files.
    /// The real photo of issue #68 (`notes/test-files/foto-video`, from the private release with
    /// `test-files/scarica.sh`, or the folder `EYECANSEE_TEST_FILES`): its EXIF has an invalid
    /// part, and the panel shows the camera and the GPS position.
    #[test]
    #[ignore = "a photo of the private collection"]
    fn quebec_city_live() {
        let dir = std::env::var_os("EYECANSEE_TEST_FILES").map_or_else(|| std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("notes/test-files"), std::path::PathBuf::from);
        let path = dir.join("foto-video/Quebec City.jpg");
        let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e} (test-files/scarica.sh)", path.display()));
        assert!(exif::Reader::new().read_from_container(&mut std::io::Cursor::new(&bytes)).is_err(), "no longer an invalid EXIF");
        let meta = read_file(&bytes, "Quebec City.jpg").unwrap();
        let (lat, lon) = meta.gps.expect("GPS position");
        // The file says East (exiftool too), although Quebec City is West. Where it was taken is not
        // written here.
        assert!((0.0..90.0).contains(&lat) && (0.0..180.0).contains(&lon) && lat.fract() != 0.0 && lon.fract() != 0.0, "not a position to the North and East");
        assert!(meta.fields.iter().any(|(_, l, _)| *l == "meta-make"), "{:?}", meta.fields);
        assert!(super::exif_fields(&bytes).is_some_and(|(f, _)| f.iter().any(|f| f.tag == Tag::GPSLatitude)));
    }

    #[test]
    fn raw_not_on_tiff() {
        // An Olympus ORF: a TIFF with "IIRO" in its header, which kamadak-exif does not read.
        let model = field(Tag::Model, Value::Ascii(vec![b"E-M10".to_vec()]));
        let mut writer = Writer::new();
        writer.push_field(&model);
        let mut tiff = std::io::Cursor::new(Vec::new());
        writer.write(&mut tiff, true).unwrap();
        let orf = [&b"IIRO"[..], &tiff.get_ref()[4..]].concat();
        let meta = super::read(&orf).unwrap();
        assert!(meta.fields.iter().any(|(_, l, v)| *l == "meta-model" && v == "E-M10"));
    }

    /// An altitude written as another type than the standard's (a whole number): saved as the
    /// number, as the others, not with the EXIF library's unit, which the panel would say twice
    /// (audit 4.16, MU).
    #[test]
    fn altitude_of_another_type() {
        let mut writer = Writer::new();
        let fields = [field(Tag::Make, Value::Ascii(vec![b"Xiaomi".to_vec()])), field(Tag::GPSAltitude, Value::Short(vec![98]))];
        for f in &fields {
            writer.push_field(f);
        }
        let mut tiff = std::io::Cursor::new(Vec::new());
        writer.write(&mut tiff, false).unwrap();
        let meta = super::read(tiff.get_ref()).unwrap();
        assert_eq!(meta.fields.iter().find(|(_, l, _)| *l == "meta-altitude").map(|(_, _, v)| v.as_str()), Some("98"));
    }

    #[test]
    fn exif_for_a_copy() {
        let fields = [
            field(Tag::Make, Value::Ascii(vec![b"SONY".to_vec()])),
            field(Tag::Compression, Value::Short(vec![7])),
            field(Tag::DateTimeOriginal, Value::Ascii(vec![b"2018:03:13 16:38:58".to_vec()])),
            field(Tag::MakerNote, Value::Undefined(b"offsets into the original".to_vec(), 0)),
            field(Tag::GPSAltitude, Value::Rational(vec![(98, 1).into()])),
        ];
        let mut writer = Writer::new();
        for f in &fields {
            writer.push_field(f);
        }
        let mut tiff = std::io::Cursor::new(Vec::new());
        writer.write(&mut tiff, true).unwrap();

        let chunk = super::exif_chunk(tiff.get_ref()).unwrap();
        let exif = exif::Reader::new().read_raw(chunk).unwrap();
        let has = |tag| exif.get_field(tag, In::PRIMARY).is_some();
        assert!(has(Tag::Make) && has(Tag::DateTimeOriginal) && has(Tag::GPSAltitude));
        assert!(!has(Tag::Compression) && !has(Tag::MakerNote));
        assert_eq!(super::exif_chunk(b"not an image"), None);
        // A broken entry and a TIFF tag in the EXIF directory stay out; the rest is written.
        let broken = field(Tag(exif::Context::Exif, 0), Value::Unknown(0, 0, 0));
        assert!(!super::keep_field(&broken) && !super::keep_field(&field(Tag(exif::Context::Exif, 0xFE), Value::Long(vec![0]))));
        // HostComputer ("iPhone 13 mini") stays, in every rewritten EXIF and in a TIFF copy.
        let host = field(Tag(exif::Context::Tiff, 0x013C), Value::Ascii(vec![b"iPhone 13 mini".to_vec()]));
        assert!(super::keep_field(&host));
        let written = super::write_exif(&[host], true).unwrap();
        assert!(crate::meta_write::tiff_fields(&written).iter().any(|f| f.0 == crate::meta_write::Dir::Main && f.1 == 0x013C));
        let make = field(Tag::Make, Value::Ascii(vec![b"SAMSUNG".to_vec()]));
        let written = super::write_exif(&[make, broken], true).unwrap();
        assert!(exif::Reader::new().read_raw(written).unwrap().get_field(Tag::Make, In::PRIMARY).is_some());
    }

    /// A TIFF block with Make and the maker note `note`.
    fn with_note(note: &[u8]) -> Vec<u8> {
        let mut writer = Writer::new();
        let (make, note) = (field(Tag::Make, Value::Ascii(vec![b"Apple".to_vec()])), field(Tag::MakerNote, Value::Undefined(note.to_vec(), 0)));
        writer.push_field(&make);
        writer.push_field(&note);
        let mut tiff = std::io::Cursor::new(Vec::new());
        writer.write(&mut tiff, false).unwrap();
        tiff.into_inner()
    }

    fn note_of(chunk: Vec<u8>) -> Option<Vec<u8>> {
        let exif = exif::Reader::new().read_raw(chunk).unwrap();
        assert!(exif.get_field(Tag::Make, In::PRIMARY).is_some());
        exif.get_field(Tag::MakerNote, In::PRIMARY).and_then(|f| match &f.value {
            Value::Undefined(v, _) => Some(v.clone()),
            _ => None,
        })
    }

    /// A maker note whose offsets count from its own start (Apple, Fujifilm…) goes into the EXIF
    /// of a converted copy as it was; one counting from the start of the original EXIF (Canon,
    /// Samsung…) stays out, and so does every maker note of a RAW file (`exif_fields`), and one
    /// too big for a JPEG.
    #[test]
    fn maker_note_that_can_move() {
        let apple = [&b"Apple iOS\0\0\x01MM"[..], &[0, 1, 0, 1, 0, 9, 0, 0, 0, 1, 0, 0, 0, 15, 0, 0, 0, 0]].concat();
        let canon = b"\0\x01\0\x03\0\x01\0\0\0\x26\0\0\x01\x2c".to_vec();
        let fuji = [&b"FUJIFILM\x0c\0\0\0"[..], &[0x30, 0x30, 0x31, 0x30]].concat();
        assert_eq!(note_of(super::exif_chunk(&with_note(&apple)).unwrap()), Some(apple.clone()));
        assert_eq!(note_of(super::exif_chunk(&with_note(&fuji)).unwrap()), Some(fuji));
        assert_eq!(note_of(super::exif_chunk(&with_note(&canon)).unwrap()), None);
        assert!(super::exif_fields(&with_note(&apple)).unwrap().0.iter().all(|f| f.tag != Tag::MakerNote), "RAW files go without it");
        let huge = [&apple[..], &vec![0; 70_000]].concat();
        assert_eq!(note_of(super::exif_chunk(&with_note(&huge)).unwrap()), None, "too big for a JPEG");
    }

    #[test]
    fn video_fields() {
        // Every place here is made up.
        assert_eq!(iso6709("+12.3000+067.8000/"), Some((12.3, 67.8, None)));
        assert_eq!(iso6709("-12.3000+167.8000+012.500/"), Some((-12.3, 167.8, Some(12.5))));
        assert_eq!(iso6709("nonsense"), None);
        // R35.2: not a place on Earth.
        for s in ["+inf+inf/", "+nan+010.0/", "+10.0+nan/", "+95.0+010.0/", "-10.0-200.0/", "+95.0+200.0+12.0/"] {
            assert_eq!(iso6709(s), None, "{s}");
        }
        assert_eq!(iso6709("+90.0-180.0/"), Some((90.0, -180.0, None)));
        assert_eq!(iso6709("+10.0+020.0+inf/"), Some((10.0, 20.0, None)), "the place without its altitude");
        let lost = crate::mpv::Info { tags: vec![("location", "+inf+inf/".into())], duration: None, video: None, audio: None };
        let m = from_video(&lost, 1);
        assert!(m.gps.is_none() && super::Meta::from_json(&m.to_json()).is_some(), "shown, or read again from the file each time");
        assert_eq!(local_time("1904-01-01T00:00:00.000000Z"), None);
        // Written twice by FFmpeg 9 in a converted MP4.
        assert!(local_time("2026-10-21T09:04:07.000000Z;2026-10-21T09:04:07Z").is_some());
        assert_eq!(trimmed(29.976), "29.98");
        assert_eq!(trimmed(48.0), "48");
        let info = crate::mpv::Info {
            tags: vec![("creation_time", "2026-01-01T12:00:00.000000Z".into()), ("com.android.version", "15".into()), ("location", "+12.3000+067.8000/".into()), ("speed_average_kmh", "32".into()), ("speed_top_kmh", "51".into())],
            duration: Some(180.0),
            video: Some(("hevc".into(), [1920, 1080], 90, Some(30.0))),
            audio: Some(("aac".into(), Some(48000), Some(2))),
        };
        let m = from_video(&info, 45_000_000);
        let get = |l: &str| m.fields.iter().find(|(_, label, _)| *label == l).map(|(_, _, v)| v.as_str());
        assert_eq!(get("meta-software"), Some("Android 15"));
        // The numbers only, as the frames a second: units and words come from the language files
        // where they are shown (audit 4.16, MU); the audio's codec, kHz and channels apart.
        assert_eq!((get("meta-width"), get("meta-height")), (Some("1080"), Some("1920"))); // turned
        assert_eq!(get("meta-video-codec"), Some("H.265 (HEVC)"));
        // The number only: its unit comes from the language files where it is shown (audit 4.16).
        assert_eq!(get("meta-fps"), Some("30"));
        assert_eq!(get("meta-audio"), Some("AAC\u{1}48\u{1}2"));
        assert_eq!(get("meta-bitrate"), Some("2"));
        assert_eq!(get("meta-duration"), Some("3:00"));
        assert!(get("meta-taken").is_some());
        assert_eq!(m.gps, Some((12.3, 67.8)));
        assert_eq!((get("meta-speed-avg"), get("meta-speed-max")), (Some("32"), Some("51")));
        // An MKV written by Convert and resize: the date only as `date_recorded`.
        let mkv = crate::mpv::Info { tags: vec![("date_recorded", "2026-10-19T15:11:29.000000Z".into())], duration: None, video: None, audio: None };
        let m = from_video(&mkv, 1);
        assert!(m.fields.iter().any(|(_, l, _)| *l == "meta-taken"));
        assert_eq!(super::video_start(&mkv), Some(1_792_422_689));
        // A size the file does not say and no frame gave (`mpv::decoded_size`): none, never
        // "0 × 0" (an MPEG-4 Part 2 video in an MP4, Piero, 24/12); the rest stays.
        let unknown = crate::mpv::Info { video: Some(("mpeg4".into(), [0, 0], 90, None)), ..Default::default() };
        let m = from_video(&unknown, 1);
        assert_eq!(m.fields.iter().map(|f| f.1).collect::<Vec<_>>(), ["meta-video-codec"]);
        assert!(super::Meta::from_json(&m.to_json()).is_some());
        // Kept as 0 × 0 by a version before: as not kept, so the file is read again.
        for side in ["meta-width", "meta-height"] {
            let kept = super::Meta { fields: vec![(super::Group::Image, side, "0".into()), (super::Group::Image, "meta-video-codec", "mpeg4".into())], gps: None };
            assert!(super::Meta::from_json(&kept.to_json()).is_none(), "{side}");
        }
    }

    #[test]
    fn image_without_exif() {
        let img = image::DynamicImage::ImageRgba8(image::RgbaImage::new(30, 20));
        let mut png = Vec::new();
        img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let m = read_file(&png, "a.png").unwrap();
        let get = |l: &str| m.fields.iter().find(|(_, label, _)| *label == l).map(|(_, _, v)| v.as_str());
        assert_eq!(get("meta-format"), Some("PNG"));
        assert_eq!((get("meta-width"), get("meta-height")), (Some("30"), Some("20")));
        assert_eq!((get("meta-color"), get("meta-depth")), (Some("meta-color-rgba"), Some("8 bit")));
        assert!(read_file(b"not an image", "a.txt").is_none());
    }

    /// The caption of a JPEG from its EXIF, IPTC and XMP as the MWG guidelines say (`mwg`), and
    /// from its sidecar when that has one; a sidecar without a caption leaves the rules as they are.
    #[test]
    fn caption_from_three_places() {
        use crate::meta_write::{JPEG_PHOTOSHOP, JPEG_XMP, irb_of_iim, resource};
        let mut writer = Writer::new();
        let description = field(Tag::ImageDescription, Value::Ascii(vec![b"From EXIF".to_vec()]));
        writer.push_field(&description);
        let mut tiff = std::io::Cursor::new(Vec::new());
        writer.write(&mut tiff, false).unwrap();
        let xmp = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:description><rdf:Alt><rdf:li xml:lang="x-default">From XMP</rdf:li></rdf:Alt></dc:description></rdf:Description></rdf:RDF></x:xmpmeta>"#;
        let iim = crate::xmp::tests::iim(&[(120, "From IPTC")]);
        let seg = |marker: u8, parts: &[&[u8]]| {
            let body = parts.concat();
            [&[0xFF, marker][..], &((body.len() + 2) as u16).to_be_bytes(), &body].concat()
        };
        let jpeg = |exif: bool, digest: &[u8]| {
            let irb = [irb_of_iim(&iim), resource(1061, digest)].concat();
            let exif = if exif { seg(0xE1, &[b"Exif\0\0", tiff.get_ref()]) } else { Vec::new() };
            [&[0xFF, 0xD8][..], &exif, &seg(0xE1, &[JPEG_XMP, xmp.as_bytes()]), &seg(0xED, &[JPEG_PHOTOSHOP, &irb]), &[0xFF, 0xD9]].concat()
        };
        let caption = |bytes: &[u8], sidecar: Option<&crate::sidecar::Sidecar>| {
            let m = super::read_file_with(bytes, "a.jpg", sidecar).unwrap();
            m.fields.into_iter().find(|(_, l, _)| *l == "meta-xmp-caption").map(|(_, _, v)| v)
        };
        let current = md5::compute(&iim).0;
        assert_eq!(caption(&jpeg(true, &current), None).as_deref(), Some("From EXIF"));
        assert_eq!(caption(&jpeg(false, &current), None).as_deref(), Some("From XMP"));
        assert_eq!(caption(&jpeg(false, &[0; 16]), None).as_deref(), Some("From IPTC"));
        // The same with fill bytes before the segments (Q31).
        let fill = crate::ultrahdr::tests::with_fill;
        assert_eq!(caption(&fill(&jpeg(false, &current)), None).as_deref(), Some("From XMP"));
        assert_eq!(caption(&fill(&jpeg(false, &[0; 16])), None).as_deref(), Some("From IPTC"));
        assert!(super::parse(&fill(&jpeg(true, &current))).is_some(), "EXIF");
        let sidecar = |xmp: &str| crate::sidecar::Sidecar { name: "a.xmp".into(), xmp: xmp.as_bytes().to_vec() };
        let other = xmp.replace("From XMP", "From the sidecar");
        assert_eq!(caption(&jpeg(true, &current), Some(&sidecar(&other))).as_deref(), Some("From the sidecar"));
        let without = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:xmp="http://ns.adobe.com/xap/1.0/" xmp:Rating="3"/></rdf:RDF></x:xmpmeta>"#;
        assert_eq!(caption(&jpeg(false, &current), Some(&sidecar(without))).as_deref(), Some("From XMP"));
        assert_eq!(caption(&jpeg(true, &current), Some(&sidecar(without))).as_deref(), Some("From EXIF"));
    }

    #[test]
    fn image_rows_in_one_order() {
        use super::Group::{Camera, Image};
        // As a CR2 came (EXIF width, height and colour space after the header's colour) and as a
        // DNG came (no colour space): the same order for both.
        let mut cr2 = vec![
            (Image, "meta-format", String::new()),
            (Image, "meta-color", String::new()),
            (Image, "meta-depth", String::new()),
            (Camera, "meta-make", String::new()),
            (Image, "meta-width", String::new()),
            (Image, "meta-height", String::new()),
            (Image, "meta-colorspace", String::new()),
        ];
        super::order_image(&mut cr2);
        let labels = |f: &[(super::Group, &'static str, String)]| f.iter().map(|(_, l, _)| *l).collect::<Vec<_>>();
        assert_eq!(labels(&cr2), ["meta-format", "meta-width", "meta-height", "meta-make", "meta-color", "meta-depth", "meta-colorspace"]);
        let mut dng: Vec<_> = ["meta-format", "meta-width", "meta-height", "meta-color", "meta-depth"].map(|l| (Image, l, String::new())).into();
        super::order_image(&mut dng);
        assert_eq!(labels(&dng), ["meta-format", "meta-width", "meta-height", "meta-color", "meta-depth"]);
    }

    #[test]
    fn meta_roundtrip() {
        // The place is made up.
        let m = super::Meta { fields: vec![(super::Group::Shot, "meta-taken", "2026-01-01 12:00:00".into()), (super::Group::Gps, "meta-altitude", "12".into())], gps: Some((12.3, 67.8)) };
        assert_eq!(super::Meta::from_json(&m.to_json()), Some(m));
        // Saved with the units in the values (audit 4.16, MU), or with the sizes as stored (D238):
        // read from the file again.
        assert_eq!(super::Meta::from_json(r#"{"version":5,"fields":[],"gps":null}"#), None);
        assert_eq!(super::Meta::from_json(r#"{"version":7,"fields":[],"gps":null}"#), None);
        assert_eq!(super::Meta::from_json("{}"), None);
        assert_eq!(super::Meta::from_json(r#"{"fields":[],"gps":null}"#), None); // saved before versions
    }

    /// Every way of writing a photo again (Rotate and crop, quarter turns with and without
    /// re-encoding, batch resize, other formats) leaves no thumbnail of the original, the EXIF
    /// sizes those of the pixels written, the orientation upright.
    #[test]
    fn exif_fits_written_file() {
        use crate::batch::{Job, Size};
        use crate::encode::{Format, Options, Original};
        use crate::transform::{Op, Turn};
        use image::{DynamicImage, RgbImage};
        // A thumbnail that is found again if any of it is left: a JPEG of the whole image.
        let img = |w, h| DynamicImage::ImageRgb8(RgbImage::from_fn(w, h, |x, y| image::Rgb([(x * 7) as u8, (y * 5) as u8, 90])));
        let thumb = Original::with_meta(img(40, 30), &[]).encode(&Options::default()).unwrap();
        let photo = |w, h| {
            let mut writer = Writer::new();
            let fields = [
                field(Tag::Make, Value::Ascii(vec![b"TestCam".to_vec()])),
                field(Tag::Orientation, Value::Short(vec![6])),
                field(Tag::PixelXDimension, Value::Short(vec![w as u16])),
                field(Tag::PixelYDimension, Value::Long(vec![h])),
            ];
            fields.iter().for_each(|f| writer.push_field(f));
            writer.set_jpeg(&thumb, In::THUMBNAIL);
            let mut tiff = std::io::Cursor::new(Vec::new());
            writer.write(&mut tiff, false).unwrap();
            let plain = Original::with_meta(img(w, h), &[]).encode(&Options::default()).unwrap();
            let len = (tiff.get_ref().len() + 8) as u16;
            [&[0xFF, 0xD8, 0xFF, 0xE1][..], &len.to_be_bytes(), b"Exif\0\0", tiff.get_ref(), &plain[2..]].concat()
        };
        let cw = Turn::default().then(Op::Cw);
        let resized = |format| Job { format, size: Size::Percent(50), ..Job::default() };
        for (w, h) in [(64, 32), (65, 33)] {
            let b = photo(w, h);
            let edit = crate::rotate::Edit { turn: Turn::default(), angle: 10.0, crop: crate::rotate::Crop { cx: -8.0, cy: 0.0, w: 20.0, h: 30.0 }, fill: None };
            let mut cropped = crate::decode::decode_full(&b, "x.jpg").unwrap();
            edit.apply(&mut cropped);
            let (turned, lossy) = crate::save_back::turned_file(&b, "x.jpg", cw).unwrap();
            assert_eq!(lossy, w % 16 != 0, "{w}: the size allows a turn without re-encoding");
            let mut out = vec![("cropped.jpg", crate::save_back::encoded_back(&b, "x.jpg", cropped).unwrap().0), ("turned.jpg", turned)];
            for (name, f) in [("x.jpg", None), ("x.png", Some(Format::Png)), ("x.webp", Some(Format::Webp)), ("x.avif", Some(Format::Avif))] {
                out.push((name, crate::batch::convert(&b, "x.jpg", &resized(f)).unwrap().1));
            }
            for (name, data) in out {
                let at = format!("{w}x{h} {name}");
                let exif = exif::Reader::new().read_from_container(&mut std::io::Cursor::new(&data)).expect(&at);
                let pixels = crate::decode::decode_full(&data, name).unwrap();
                let get = |tag| exif.get_field(tag, In::PRIMARY).and_then(|f| f.value.get_uint(0));
                assert_eq!((get(Tag::PixelXDimension), get(Tag::PixelYDimension)), (Some(pixels.width()), Some(pixels.height())), "{at}");
                assert_eq!(get(Tag::Orientation), Some(1), "{at}");
                assert!(exif.fields().all(|f| f.ifd_num != In::THUMBNAIL), "{at}");
                assert!(!data.windows(thumb.len()).any(|x| x == thumb), "{at}: the old thumbnail is still in the file");
                assert_eq!(exif.get_field(Tag::Make, In::PRIMARY).map(|f| f.display_value().to_string()), Some("\"TestCam\"".into()), "{at}");
            }
        }
    }
    /// A JPEG XL codestream of 2 × 2 pixels, lossless, with a ProPhoto profile (ImageMagick 7.1.2, libjxl 0.11.2).
    const JXL_CODESTREAM: [u8; 227] = [
        0xff, 0x0a, 0x08, 0x10, 0x10, 0xc2, 0xd7, 0x82, 0x01, 0x00, 0x04, 0x04, 0x00, 0x0c, 0x13, 0x07, 0x09, 0x90, 0xc9, 0xed, 0x9c, 0xa2, 0xd8, 0xd9,
        0x00, 0xdc, 0x67, 0x15, 0x7e, 0x7e, 0xb0, 0x2a, 0xb4, 0xf0, 0xc9, 0x57, 0x62, 0x19, 0xc7, 0xf2, 0x76, 0x56, 0x58, 0xf4, 0x51, 0xc4, 0x78, 0x31,
        0x8f, 0x9e, 0xcc, 0x65, 0xb5, 0x5a, 0xad, 0x5e, 0x5d, 0x6e, 0x05, 0x0c, 0x84, 0xcd, 0x98, 0x36, 0x73, 0xfd, 0x0f, 0x00, 0x80, 0x7b, 0xc5, 0x4e,
        0x8f, 0x6c, 0xac, 0xbd, 0x86, 0x34, 0x80, 0xcc, 0x09, 0x73, 0x67, 0xce, 0x18, 0x3a, 0x72, 0x58, 0x00, 0x00, 0x80, 0xf2, 0xeb, 0x9f, 0xc6, 0xeb,
        0xff, 0xb1, 0xeb, 0xbe, 0xfa, 0xeb, 0xf0, 0x5d, 0x27, 0x29, 0x13, 0x3e, 0xe8, 0x20, 0xfa, 0x5f, 0x8e, 0x1c, 0x00, 0x00, 0x00, 0xe0, 0x96, 0x3a,
        0x52, 0x9e, 0x34, 0x00, 0x90, 0x21, 0xc3, 0x87, 0xa8, 0xbd, 0x5c, 0x03, 0x9d, 0xae, 0x8e, 0x32, 0xf7, 0x48, 0x52, 0x1f, 0xf0, 0xc5, 0x69, 0xa3,
        0xb6, 0xed, 0x61, 0x58, 0xdc, 0x70, 0xa3, 0xd3, 0x18, 0x63, 0x00, 0x18, 0x03, 0xc0, 0x0c, 0x60, 0x06, 0x30, 0x33, 0x30, 0xc0, 0xe0, 0xfb, 0x23,
        0x2e, 0x78, 0x91, 0x3e, 0xfc, 0xaa, 0xcd, 0xca, 0x2c, 0xca, 0x9a, 0xa6, 0x29, 0x9a, 0xa0, 0x28, 0xbc, 0x70, 0x0e, 0x98, 0x9d, 0xd1, 0x91, 0x15,
        0x15, 0x51, 0x0d, 0x0d, 0x91, 0x90, 0x90, 0x08, 0xc5, 0x88, 0x4c, 0xc4, 0x44, 0x14, 0x08, 0x04, 0x01, 0x00, 0x3c, 0x00, 0x4b, 0x18, 0x8b, 0x15,
        0xc2, 0x49, 0x43, 0x5d, 0x3e, 0x80, 0x33, 0x10, 0x01, 0x0e, 0x02,
    ];
    /// An "Exif" box's content (offset, then a TIFF with Make "Testcam", Model "Model9") compressed by `brotli -q 11`.
    const JXL_EXIF_BROTLI: [u8; 75] = [
        0xa1, 0xf8, 0x03, 0xc0, 0x3f, 0x3c, 0xbc, 0xac, 0xed, 0xfd, 0xf3, 0x86, 0x35, 0x08, 0x85, 0x11, 0x1a, 0xeb, 0xc4, 0x6b, 0x8c, 0x28, 0x26, 0x15,
        0xc7, 0x4e, 0x91, 0x50, 0x83, 0x62, 0xf4, 0x3f, 0x6c, 0xa9, 0x6b, 0x03, 0x54, 0x8a, 0x68, 0x48, 0x50, 0x61, 0x12, 0x4d, 0x09, 0x4a, 0x4c, 0xa3,
        0x2b, 0x47, 0x60, 0x1b, 0x3d, 0x39, 0x02, 0xd7, 0xe8, 0x4b, 0x11, 0x82, 0xa4, 0x23, 0x45, 0x08, 0x60, 0xbc, 0x79, 0xbd, 0x57, 0x8b, 0x0b, 0x44,
        0x1a, 0x82, 0x00,
    ];
    /// An XMP packet with xmp:Rating 4, compressed by `brotli -q 11`.
    const JXL_XMP_BROTLI: [u8; 191] = [
        0xa1, 0xb0, 0x08, 0x00, 0xe1, 0x38, 0xb0, 0x63, 0x99, 0x75, 0xf2, 0xc9, 0x3c, 0x39, 0x2e, 0x78, 0x16, 0xe7, 0x54, 0x3e, 0xd3, 0x48, 0x07, 0x60,
        0x3d, 0xe6, 0xbc, 0xf1, 0x63, 0xb9, 0x23, 0x7c, 0x20, 0xfe, 0xfb, 0xdf, 0x5a, 0xd6, 0x56, 0x6d, 0xad, 0xb7, 0xc0, 0x82, 0x97, 0xa8, 0x2d, 0x89,
        0x25, 0x10, 0x4f, 0xb7, 0x89, 0x8f, 0x8f, 0x6f, 0x26, 0xb2, 0x65, 0xf8, 0xf4, 0x44, 0x50, 0x47, 0x92, 0xd9, 0xef, 0x9e, 0x14, 0x51, 0xf1, 0xfe,
        0xf9, 0x93, 0x2f, 0xdc, 0xa5, 0x5a, 0xf9, 0x51, 0xbc, 0x27, 0x8d, 0xff, 0x22, 0xd7, 0xb7, 0x4b, 0x52, 0x57, 0xf7, 0x60, 0x8a, 0x06, 0xe6, 0x55,
        0xee, 0x77, 0xf6, 0xe5, 0x52, 0x0d, 0x27, 0xb0, 0xc1, 0xa3, 0x61, 0x98, 0x49, 0x2c, 0x84, 0xf9, 0xc6, 0x0b, 0x8c, 0xe7, 0x7a, 0xab, 0xec, 0xa8,
        0x13, 0x68, 0xfb, 0xa8, 0xf2, 0xe9, 0xe4, 0x61, 0xe2, 0x04, 0x56, 0x10, 0x68, 0x79, 0xd1, 0xed, 0xbf, 0xe8, 0x6c, 0xa4, 0x8b, 0x96, 0xca, 0xb1,
        0x77, 0x44, 0xb8, 0x84, 0x12, 0x40, 0x6a, 0x62, 0xc2, 0xbc, 0xb2, 0xa2, 0x65, 0x60, 0x48, 0x29, 0x16, 0xb4, 0x2b, 0x96, 0x67, 0x38, 0x36, 0xb6,
        0x54, 0xc6, 0x7f, 0x0b, 0x72, 0x12, 0xb0, 0x53, 0x16, 0x1b, 0x0f, 0x02, 0x93, 0x6b, 0xba, 0x0c, 0xcd, 0x2f, 0x3c, 0x1d, 0x23, 0x4c, 0x01,
    ];
    /// A whole JPEG XL file of the same pixels in sRGB, without a profile (ImageMagick 7.1.2).
    const JXL_SRGB: [u8; 81] = [
        0x00, 0x00, 0x00, 0x0c, 0x4a, 0x58, 0x4c, 0x20, 0x0d, 0x0a, 0x87, 0x0a, 0x00, 0x00, 0x00, 0x14, 0x66, 0x74, 0x79, 0x70, 0x6a, 0x78, 0x6c, 0x20,
        0x00, 0x00, 0x00, 0x00, 0x6a, 0x78, 0x6c, 0x20, 0x00, 0x00, 0x00, 0x09, 0x6a, 0x78, 0x6c, 0x6c, 0x0a, 0x00, 0x00, 0x00, 0x28, 0x6a, 0x78, 0x6c,
        0x63, 0xff, 0x0a, 0x08, 0x10, 0xfc, 0x40, 0x02, 0x08, 0x04, 0x01, 0x00, 0x4c, 0x00, 0x4b, 0x18, 0x8b, 0x15, 0x42, 0x8a, 0x06, 0xed, 0xc5, 0x07,
        0x70, 0x06, 0x06, 0x22, 0x08, 0xc0, 0x41, 0x42, 0x00,
    ];

    /// A JPEG XL container as libjxl writes it, with its EXIF and XMP compressed (`brob`) before or
    /// after the codestream.
    fn jxl_file(after: bool) -> Vec<u8> {
        let boxed = |kind: &[u8], data: &[u8]| [&(8 + data.len() as u32).to_be_bytes()[..], kind, data].concat();
        let meta = [boxed(b"brob", &[&b"Exif"[..], &JXL_EXIF_BROTLI].concat()), boxed(b"brob", &[&b"xml "[..], &JXL_XMP_BROTLI].concat())].concat();
        let code = boxed(b"jxlc", &JXL_CODESTREAM);
        let (first, second) = if after { (code, meta) } else { (meta, code) };
        [b"\0\0\0\x0CJXL \r\n\x87\n".to_vec(), boxed(b"ftyp", b"jxl \0\0\0\0jxl "), first, second].concat()
    }

    /// JPEG XL (#213): the EXIF and XMP of its compressed boxes, before or after the codestream,
    /// and its colour profile reach a converted copy; the metadata panel shows them. A plain sRGB
    /// file gets no profile.
    #[test]
    fn jpeg_xl_metadata() {
        use crate::encode::{Format, Options, Original};
        use image::ImageDecoder;
        let has = |m: Option<super::Meta>, label: &str, value: &str| m.is_some_and(|m| m.fields.iter().any(|(_, l, v)| *l == label && v == value));
        for after in [false, true] {
            let jxl = jxl_file(after);
            let icc = jxl_oxide::integration::JxlDecoder::new(std::io::Cursor::new(&jxl)).unwrap().icc_profile().unwrap().unwrap();
            assert!(has(super::read_file_with(&jxl, "a.jxl", None), "meta-make", "Testcam"), "panel, after: {after}");
            assert!(has(super::read_file_with(&jxl, "a.jxl", None), "meta-xmp-rating", "4 / 5"), "panel, after: {after}");
            let original = Original::with_meta_of(crate::decode::decode_full(&jxl, "a.jxl").unwrap(), &jxl, "a.jxl");
            for format in [Format::Jpeg, Format::Png] {
                let copy = original.encode(&Options { format, ..Options::default() }).unwrap();
                let name = format!("a.{}", format.ext());
                assert!(has(super::read_file_with(&copy, &name, None), "meta-make", "Testcam"), "{name}, after: {after}");
                assert!(has(super::read_file_with(&copy, &name, None), "meta-xmp-rating", "4 / 5"), "{name}, after: {after}");
                let mut d = image::ImageReader::new(std::io::Cursor::new(&copy)).with_guessed_format().unwrap().into_decoder().unwrap();
                assert_eq!(d.icc_profile().unwrap().as_ref(), Some(&icc), "{name}, after: {after}");
            }
        }
        // The panel has the boxes but not the coded pixels (`meta_read`): left at zero.
        let mut sparse = jxl_file(true);
        let code = sparse.windows(4).position(|w| w == b"jxlc").unwrap() + 4;
        sparse[code..code + JXL_CODESTREAM.len()].fill(0);
        assert!(has(super::read_file_with(&sparse, "a.jxl", None), "meta-make", "Testcam"));
        assert!(has(super::read_file_with(&sparse, "a.jxl", None), "meta-xmp-rating", "4 / 5"));
        let plain = Original::with_meta_of(crate::decode::decode_full(&JXL_SRGB, "a.jxl").unwrap(), &JXL_SRGB, "a.jxl");
        assert!(!plain.has_meta());
    }

    /// A thumbnail in two strips: its two values are the places of the tables of offsets and
    /// lengths, not a strip. Nothing outside the thumbnail is blanked (#219): the maker's name
    /// written after those tables stays.
    #[test]
    fn thumbnail_in_strips_blanks_nothing_else() {
        // Big-endian TIFF: IFD0 (Make) at 8, IFD1 at 26 with StripOffsets and StripByteCounts of
        // two LONGs each (tables at 56 and 64), the Make at 72, the two strips from 84.
        let entry = |tag: u16, kind: u16, count: u32, value: u32| [&tag.to_be_bytes()[..], &kind.to_be_bytes(), &count.to_be_bytes(), &value.to_be_bytes()].concat();
        let mut t = b"MM\0*".to_vec();
        t.extend(8u32.to_be_bytes());
        t.extend(1u16.to_be_bytes());
        t.extend(entry(0x010F, 2, 12, 72));
        t.extend(26u32.to_be_bytes());
        t.extend(2u16.to_be_bytes());
        t.extend(entry(0x0111, 4, 2, 56));
        t.extend(entry(0x0117, 4, 2, 64));
        t.extend(0u32.to_be_bytes());
        for v in [84u32, 104, 20, 20] {
            t.extend(v.to_be_bytes());
        }
        t.extend(b"Camera Make\0");
        t.extend([7; 40]);
        super::fit_exif(&mut t, 10, 10);
        assert_eq!(&t[72..84], b"Camera Make\0");
        let exif = exif::Reader::new().read_raw(t).unwrap();
        assert_eq!(exif.get_field(Tag::Make, In::PRIMARY).map(|f| f.display_value().to_string()), Some("\"Camera Make\"".into()));
        assert!(exif.fields().all(|f| f.ifd_num != In::THUMBNAIL));
    }

    /// An entry of a big-endian directory: tag, type, count, value.
    fn entry(tag: u16, kind: u16, count: u32, value: u32) -> Vec<u8> {
        [&tag.to_be_bytes()[..], &kind.to_be_bytes(), &count.to_be_bytes(), &value.to_be_bytes()].concat()
    }

    /// RILDUB R35.1: an EXIF made up, with a thumbnail of 20 bytes at 80 before everything else, and said
    /// to be `len` bytes at `start`.
    fn thumbnail_first(start: u32, len: u32) -> Vec<u8> {
        // The first directory at 8, the thumbnail's at 50; then the make at 100, the EXIF directory at
        // 112, the maker note at 130, the GPS directory at 140, the latitude at 158.
        let mut t = [&b"MM\0*"[..], &8u32.to_be_bytes(), &3u16.to_be_bytes()].concat();
        t.extend([entry(0x010F, 2, 12, 100), entry(0x8769, 4, 1, 112), entry(0x8825, 4, 1, 140), 50u32.to_be_bytes().to_vec()].concat());
        t.extend([&2u16.to_be_bytes()[..], &entry(0x0201, 4, 1, start), &entry(0x0202, 4, 1, len), &0u32.to_be_bytes()].concat());
        t.extend([7; 20]);
        t.extend(b"Made-up mak\0");
        t.extend([&1u16.to_be_bytes()[..], &entry(0x927C, 7, 10, 130), &0u32.to_be_bytes(), b"a made-up!"].concat());
        t.extend([&1u16.to_be_bytes()[..], &entry(2, 5, 3, 158), &0u32.to_be_bytes()].concat());
        t.extend([10u32, 1, 30, 1, 7, 1].iter().flat_map(|v| v.to_be_bytes()));
        assert_eq!(t.len(), 182);
        t
    }

    /// RILDUB R35.1: a thumbnail said longer than it is, or to be where something else is, takes nothing
    /// with it: what comes after it (the make, the maker note, the position) went to zero too, in the
    /// user's own file, turned without loss.
    #[test]
    fn a_thumbnail_said_wrong_takes_nothing_with_it() {
        let fields = |t: &[u8]| {
            let exif = exif::Reader::new().read_raw(t.to_vec()).unwrap();
            exif.fields().filter(|f| f.ifd_num == In::PRIMARY).map(|f| format!("{} {:?}", f.tag, f.value)).collect::<Vec<_>>()
        };
        let whole = thumbnail_first(80, 20);
        let all = fields(&whole);
        assert_eq!(all.len(), 3, "{all:?}");
        // As long as it is: its bytes go, and nothing else.
        let mut t = whole.clone();
        super::fit_exif(&mut t, 10, 10);
        assert_eq!((&t[80..100], &t[100..], fields(&t)), (&[0; 20][..], &whole[100..], all.clone()));
        // One byte more; past the end; the make, the EXIF directory, the maker note, the GPS directory, the
        // latitude; the first directory; all of it.
        for (start, len, gone) in [(80, 21, 20), (80, 1000, 20), (80, u32::MAX, 20), (105, 2, 0), (112, 2, 0), (135, 2, 0), (150, 2, 0), (170, 2, 0), (20, 4, 0), (0, 182, 20)] {
            let mut t = thumbnail_first(start, len);
            super::fit_exif(&mut t, 10, 10);
            // What is of the thumbnail alone goes: it shows what was cropped away.
            assert_eq!((t[80..100] == [0; 20], t[80..100] == whole[80..100]), (gone == 20, gone == 0), "{len} bytes at {start}");
            assert_eq!((&t[100..], fields(&t)), (&whole[100..], all.clone()), "{len} bytes at {start}");
            assert_eq!(t[46..50], [0; 4], "{len} bytes at {start}: no thumbnail any more");
        }
        // With a value of a kind not known, where the others are cannot be told: a whole JPEG goes, nothing else.
        for (start, len, gone) in [(80, 20, true), (80, 21, false), (81, 19, false), (80, 1000, false)] {
            let mut t = thumbnail_first(start, len);
            (t[13], t[80], t[81], t[98], t[99]) = (129, 0xFF, 0xD8, 0xFF, 0xD9);
            let whole = t.clone();
            super::fit_exif(&mut t, 10, 10);
            assert_eq!((t[80..100] == [0; 20], t[80..100] == whole[80..100]), (gone, !gone), "a kind not known, {len} bytes at {start}");
            assert_eq!(t[100..], whole[100..], "a kind not known, {len} bytes at {start}");
        }
        // In the file: a JPEG whose size allows a turn without decoding it.
        let img = image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(32, 16, image::Rgb([90; 3])));
        let plain = crate::encode::Original::with_meta(img, &[]).encode(&Default::default()).unwrap();
        for len in [20, 21, 1000] {
            let app1 = [&[0xFF, 0xE1][..], &190u16.to_be_bytes(), b"Exif\0\0", &thumbnail_first(80, len)].concat();
            let jpeg = [&plain[..2], &app1, &plain[2..]].concat();
            let turned = crate::transform::jpeg_lossless(&jpeg, crate::transform::Turn::default().then(crate::transform::Op::Cw)).unwrap();
            let exif = crate::jpeg_segments::segments(&turned).into_iter().find(|&(m, s, _)| m == 0xE1 && turned[s + 4..].starts_with(b"Exif\0\0")).map(|(_, s, e)| &turned[s + 10..e]).unwrap();
            assert_eq!(fields(exif), all, "turned, {len} bytes");
        }
    }

    /// RILDUB R35.1: where the first directory is not followed by the place of the next one, as the standard
    /// asks, the four bytes there are the start of its first value, and stay.
    #[test]
    fn a_value_where_the_next_directory_is_told_stays() {
        let mut t = [&b"MM\0*"[..], &8u32.to_be_bytes(), &1u16.to_be_bytes(), &entry(0x010F, 2, 12, 22), b"Made-up mak\0"].concat();
        let before = t.clone();
        super::fit_exif(&mut t, 10, 10);
        assert_eq!(t, before);
    }

    /// Audit N15.d4: a position that is not a number, or not on the Earth, is none: its details could
    /// not be read back from the cache, and were read from the file each time.
    #[test]
    fn a_position_that_is_not_one_is_none() {
        let turned = |d: (u32, u32)| Value::Rational(vec![d.into(), (30, 1).into(), (0, 1).into()]);
        // Made up.
        for (lat, lon, there) in [((12, 1), (67, 1), true), ((1, 0), (67, 1), false), ((0, 0), (67, 1), false), ((12, 1), (1, 0), false), ((90, 1), (67, 1), false), ((12, 1), (180, 1), false)] {
            let fields = [field(Tag::Make, Value::Ascii(vec![b"FakeMake".to_vec()])), field(Tag::GPSLatitude, turned(lat)), field(Tag::GPSLongitude, turned(lon))];
            let meta = super::read(&super::write_exif(&fields, true).unwrap()).unwrap();
            assert_eq!(meta.gps.is_some(), there, "{lat:?} {lon:?}: {:?}", meta.gps);
            assert_eq!(super::Meta::from_json(&meta.to_json()).map(|m| m.gps), Some(meta.gps), "{lat:?} {lon:?}");
        }
    }
}
