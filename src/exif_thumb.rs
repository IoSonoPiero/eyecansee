//! The small picture a camera writes inside a JPEG photo (EXIF, its second directory, IFD1), as
//! the thumbnail of a phone's photo (TD3; Piero, 19/12/2026): read from the start of the file
//! only, where a phone writes it, not the whole photo of 3 to 5 MB, one at a time over the
//! phone's single line. Taken only when it can stand for the photo: whole in that start, a JPEG
//! that decodes, at least as big as the thumbnail, not bigger than the photo, with the photo's
//! proportions and no black bands; otherwise the thumbnail is made from the whole photo, as
//! before.

use std::io::Cursor;

use exif::{In, Tag};
use image::DynamicImage;

/// How much of a phone's JPEG is read for its picture inside.
pub const HEAD: u64 = 128 << 10;

/// Whether `path` is named as a JPEG, the files whose start is read for their picture inside.
pub fn named(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower.ends_with(".jpg") || lower.ends_with(".jpeg")
}

/// The picture inside the JPEG whose first bytes are `head`, upright, and the photo's own size,
/// upright; `None` when it cannot stand for a thumbnail with a long side of `side` (see above).
pub fn from_head(head: &[u8], side: u32) -> Option<(DynamicImage, [u32; 2])> {
    if !head.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return None;
    }
    let exif = exif::Reader::new().read_from_container(&mut Cursor::new(head)).ok()?;
    let uint = |tag, ifd| exif.get_field(tag, ifd).and_then(|f| f.value.get_uint(0));
    let at = uint(Tag::JPEGInterchangeFormat, In::THUMBNAIL)? as usize;
    let len = uint(Tag::JPEGInterchangeFormatLength, In::THUMBNAIL)? as usize;
    let bytes = exif.buf().get(at..at.checked_add(len)?)?;
    if !whole(bytes) {
        return None;
    }
    let own = own_size(head, &exif)?;
    // Its size before it is decoded: a picture that says it is bigger than the photo is not.
    let reader = image::ImageReader::with_format(Cursor::new(bytes), image::ImageFormat::Jpeg);
    if !fits(reader.into_dimensions().ok()?, own, side) {
        return None;
    }
    let mut thumb = image::load_from_memory_with_format(bytes, image::ImageFormat::Jpeg).ok()?;
    if banded(&thumb) {
        return None;
    }
    let mut own = own;
    if let Some(o) = uint(Tag::Orientation, In::PRIMARY).and_then(|o| u8::try_from(o).ok()).and_then(image::metadata::Orientation::from_exif) {
        thumb.apply_orientation(o);
        if crate::decode::quarter(o) {
            own.reverse();
        }
    }
    Some((thumb, own))
}

/// Whether the JPEG `bytes` ends with its end marker (some cameras pad it with zeros): a picture
/// cut short may still decode, grey where it was cut.
fn whole(bytes: &[u8]) -> bool {
    let end = bytes.iter().rposition(|&b| b != 0).map_or(0, |i| i + 1);
    bytes[..end].ends_with(&[0xFF, 0xD9])
}

/// The photo's stored size: from its frame header when the start holds it, otherwise as EXIF
/// says it.
fn own_size(head: &[u8], exif: &exif::Exif) -> Option<[u32; 2]> {
    use image::ImageDecoder;
    if let Ok(d) = image::codecs::jpeg::JpegDecoder::new(Cursor::new(head)) {
        let (w, h) = d.dimensions();
        return Some([w, h]);
    }
    let uint = |tag| exif.get_field(tag, In::PRIMARY).and_then(|f| f.value.get_uint(0));
    Some([uint(Tag::PixelXDimension)?, uint(Tag::PixelYDimension)?])
}

/// The longest side of a picture inside: larger ones are not decoded for a thumbnail, as a few KB
/// can say any size, tens of MB once decoded (audit M30.5).
const LONGEST: u32 = 4096;

/// Whether a picture of `(w, h)` stands for a photo of `own` in a thumbnail of `side`: at least
/// that long, at most `LONGEST`, no bigger than the photo, with its proportions (3% apart at most: rounding; a
/// picture of another shape has black bands, or another crop).
fn fits((w, h): (u32, u32), [ow, oh]: [u32; 2], side: u32) -> bool {
    if w == 0 || h == 0 || ow == 0 || oh == 0 || w.max(h) < side || w.max(h) > LONGEST || w > ow || h > oh {
        return false;
    }
    let (a, b) = (u64::from(w) * u64::from(oh), u64::from(h) * u64::from(ow));
    a.abs_diff(b) * 100 <= b * 3
}

/// Whether the picture has black bands: its first and last rows, or its first and last columns,
/// all black, and the rest not. A dark photo may be taken for one: it is then made from the
/// whole file, as before.
fn banded(img: &DynamicImage) -> bool {
    const DARK: u8 = 24;
    let luma = img.to_luma8();
    let (w, h) = luma.dimensions();
    let dark_row = |y| (0..w).all(|x| luma.get_pixel(x, y).0[0] < DARK);
    let dark_column = |x| (0..h).all(|y| luma.get_pixel(x, y).0[0] < DARK);
    let lit = luma.pixels().any(|p| p.0[0] >= DARK);
    lit && ((dark_row(0) && dark_row(h - 1)) || (dark_column(0) && dark_column(w - 1)))
}

#[cfg(test)]
pub(crate) mod tests;
