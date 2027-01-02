//! What a picture file really is, told by its first bytes and not by its name: a TIFF of several
//! pages called ".jpg" opens as any other picture, and was saved over with its first page alone;
//! a JPEG called ".png" was refused as "animated" (#440). Everything that writes a picture, or
//! plays it, asks here and goes on as if the file had its right name.

use std::borrow::Cow;

use crate::encode::Format;

/// The name the file `bytes` (all of it, or its start) called `name` should have: the same when
/// it is right, else with the extension of what is inside. To tell the format only: the file
/// keeps its own name. A content not known, under the name of a format EyeCanSee writes, is given
/// an extension of no format: it is not written over.
pub fn real_name<'a>(bytes: &[u8], name: &'a str) -> Cow<'a, str> {
    let Some((stem, own)) = name.rsplit_once('.') else { return Cow::Borrowed(name) };
    let own = own.to_ascii_lowercase();
    let right = match told(bytes, name) {
        Some((ext, others)) => own == ext || others.contains(&own.as_str()),
        None => Format::of_file(name).is_none() && !crate::psd::is_psd(name),
    };
    if right || bytes.is_empty() { Cow::Borrowed(name) } else { Cow::Owned(format!("{stem}.{}", told(bytes, name).map_or("unknown", |t| t.0))) }
}

/// The extension of the format of `bytes`, and the others its files rightly have; `None` if not
/// known. An MPO or a JPS starts as a JPEG, and a RAW photo is often a TIFF (#215), seldom a JPEG
/// (`jpeg_raw`): those stay what their name says.
fn told(bytes: &[u8], name: &str) -> Option<(&'static str, &'static [&'static str])> {
    Some(match bytes {
        [0xFF, 0xD8, ..] if crate::decode::is_raw(name) && jpeg_raw(bytes) => return None,
        [0xFF, 0xD8, ..] => ("jpg", &["jpeg", "jfif", "jpe", "mpo", "jps"]),
        [0x89, b'P', b'N', b'G', ..] => ("png", &[]),
        [b'G', b'I', b'F', b'8', ..] => ("gif", &[]),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => ("webp", &[]),
        [b'B', b'M', ..] => ("bmp", &["dib"]),
        [b'q', b'o', b'i', b'f', ..] => ("qoi", &[]),
        [b'8', b'B', b'P', b'S', 0, 2, ..] => ("psb", &["psd"]),
        [b'8', b'B', b'P', b'S', ..] => ("psd", &[]),
        [0xFF, 0x0A, ..] | [0, 0, 0, 0x0C, b'J', b'X', b'L', b' ', ..] => ("jxl", &[]),
        [_, _, _, _, b'f', b't', b'y', b'p', ..] => return heif(bytes),
        // BigTIFF (43) too; no camera writes one.
        [b'I', b'I', 42 | 43, 0, ..] | [b'M', b'M', 0, 42 | 43, ..] => match () {
            _ if crate::decode::is_raw(name) => return None,
            _ if raw_tiff(bytes) || (Format::of_file(name) != Some(Format::Tiff) && by_its_make(bytes)) => ("dng", &[]),
            _ => ("tif", &["tiff"]),
        },
        _ if crate::decode::is_raw(name) => return None,
        _ if bytes.starts_with(b"FUJIFILMCCD-RAW") => ("raf", &[]),
        [b'I', b'I', b'R', b'O' | b'S', ..] | [b'M', b'M', b'O', b'R', ..] => ("orf", &[]),
        [b'I', b'I', b'U', 0, ..] => ("rw2", &[]),
        [0, b'M', b'R', b'M', ..] => ("mrw", &[]),
        [b'F', b'O', b'V', b'b', ..] => ("x3f", &[]),
        _ if bytes.get(6..14) == Some(b"HEAPCCDR") => ("crw", &[]),
        _ => return None,
    })
}

/// A HEIF family file by the brands of its ftyp box: AVIF (also as a `.heif`), HEIC, or a CR3.
fn heif(bytes: &[u8]) -> Option<(&'static str, &'static [&'static str])> {
    if crate::decode::is_cr3(bytes) {
        return Some(("cr3", &[]));
    }
    let size = u32::from_be_bytes(bytes.get(..4)?.try_into().ok()?) as usize;
    // The major brand, its version, then the compatible ones.
    let brands = bytes.get(8..size.min(bytes.len()))?.as_chunks::<4>().0;
    let avif = |b: &[u8; 4]| matches!(b, b"avif" | b"avis");
    match brands.first()? {
        major if avif(major) || (matches!(major, b"mif1" | b"msf1") && brands.iter().any(avif)) => Some(("avif", &["heif", "hif"])),
        b"heic" | b"heix" | b"hevc" | b"hevx" | b"heim" | b"heis" | b"mif1" | b"msf1" => Some(("heic", &["heif", "hif"])),
        _ => None,
    }
}

/// A TIFF that is a camera's RAW photo: its maker's mark after the header, or in one of its
/// directories the version of a DNG or the pixels of a sensor. Not the make of a camera alone,
/// which a developed TIFF has too (#215).
pub(crate) fn raw_tiff(bytes: &[u8]) -> bool {
    const PHOTOMETRIC: u16 = 262;
    const SUB_DIRECTORIES: u16 = 330;
    const DNG_VERSION: u16 = 50706;
    /// Of a sensor: a colour filter array, or linear.
    const SENSOR: [u32; 2] = [32803, 34892];
    /// Directories looked at: a real file has a few, a damaged one could go round for ever.
    const MOST: usize = 32;
    let little = bytes.starts_with(b"II");
    let u16_at = |at: usize| bytes.get(at..at.checked_add(2)?)?.try_into().ok().map(if little { u16::from_le_bytes } else { u16::from_be_bytes });
    let u32_at = |at: usize| bytes.get(at..at.checked_add(4)?)?.try_into().ok().map(if little { u32::from_le_bytes } else { u32::from_be_bytes });
    // Canon's CR2, Phase One's IIQ.
    if bytes.get(8..10) == Some(b"CR") || matches!(bytes.get(8..12), Some(b"IIII" | b"MMMM")) {
        return true;
    }
    // A BigTIFF is written otherwise: read as below, its pixels were taken for tags, now and then
    // of a sensor (#439). No camera writes one.
    if bytes[2..4].contains(&43) {
        return false;
    }
    let mut todo: Vec<usize> = u32_at(4).map(|at| at as usize).into_iter().collect();
    for _ in 0..MOST {
        let Some(at) = todo.pop() else { return false };
        let entries = usize::from(u16_at(at).unwrap_or(0));
        for entry in (0..entries).map(|n| at + 2 + n * 12) {
            let (Some(tag), Some(kind), Some(count), Some(value)) = (u16_at(entry), u16_at(entry + 2), u32_at(entry + 4), u32_at(entry + 8)) else { break };
            match tag {
                DNG_VERSION => return true,
                PHOTOMETRIC if SENSOR.contains(&if kind == 3 { u16_at(entry + 8).map_or(0, u32::from) } else { value }) => return true,
                SUB_DIRECTORIES if count == 1 => todo.push(value as usize),
                SUB_DIRECTORIES => todo.extend((0..(count as usize).min(MOST)).filter_map(|n| u32_at(value as usize + n * 4)).map(|at| at as usize)),
                _ => {}
            }
            // The last are looked at first: of the others none would be reached.
            todo.drain(..todo.len().saturating_sub(MOST));
        }
        todo.extend(u32_at(at + 2 + entries * 12).filter(|next| *next != 0).map(|next| next as usize));
    }
    false
}

/// A TIFF that rawler takes for a camera's RAW by its make: a few makers' have no mark nor
/// pixels `raw_tiff` knows (Samsung, Leaf, an old Kodak). A developed TIFF of such a camera too,
/// so asked only when it is not called ".tif": taken for a RAW it still opens, and is not
/// written over.
fn by_its_make(bytes: &[u8]) -> bool {
    std::panic::catch_unwind(|| crate::raw_meta::raw_decoder(&rawler::rawsource::RawSource::new_from_slice(bytes)).is_ok()).unwrap_or(false)
}

/// Whether the file `bytes` with the name of a RAW photo, which starts as a JPEG, may be one all
/// the same: it has no end (the Konica Minolta DiMAGE G600 writes the sensor's data right after
/// the EXIF), or data after the picture that are not a phone's. rawler is not asked, as
/// `raw_meta::raw_decoder` says. Of the start of a file nothing is known yet: the whole is looked
/// at before it is written.
fn jpeg_raw(bytes: &[u8]) -> bool {
    if bytes.len() as u64 == HEAD {
        return false;
    }
    let video = |tail: &[u8]| tail.get(4..8) == Some(b"ftyp") || crate::motion::video_start(bytes).is_some();
    let other = |end: usize| bytes[end..].iter().any(|b| *b != 0) && crate::save_back::samsung_tail(bytes).is_none() && !video(&bytes[end..]);
    crate::save_back::jpeg_end(bytes).is_none_or(|(end, mpf)| !mpf && other(end))
}

/// The bytes of the start of a file that tell a picture from another: not always a RAW photo
/// from a TIFF, whose directories may be anywhere in it.
const HEAD: u64 = 256;

/// Whether the file `path` is turned as a video: by its name, unless its first bytes are those of
/// a picture. A photo called ".mp4" was given to FFmpeg, which wrote a video over it.
pub(crate) async fn is_video(store: &crate::source::Store, path: &str) -> Result<bool, crate::source::Error> {
    if !crate::decode::is_video(path) {
        return Ok(false);
    }
    Ok(!crate::decode::is_image(&real_name(&head(store, path).await?, path)))
}

/// The first bytes of the file `path`, all of it when it is shorter (a read past the end is an error).
pub(crate) async fn head(store: &crate::source::Store, path: &str) -> Result<Vec<u8>, crate::source::Error> {
    match store.read_range(path, 0, HEAD).await {
        Err(e) if !store.size(path).await.is_ok_and(|size| size < HEAD) => Err(e),
        Err(_) => store.read(path).await,
        head => head,
    }
}

impl crate::App {
    /// `real_name` of the image at `path` once the viewer, the editor or Save as… has read it;
    /// until then its own.
    pub(crate) fn real_name<'a>(&'a self, path: &'a str) -> &'a str {
        self.real_names.get(path).map_or(path, String::as_str)
    }
}

#[cfg(test)]
mod app_tests;
#[cfg(test)]
pub(crate) mod tests;
