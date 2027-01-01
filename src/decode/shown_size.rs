//! The size of a picture as it is shown, from its header alone: the size it is stored at, turned
//! by a quarter where `decode` turns the picture (D238). The metadata panel had the stored size
//! beside the grid's and the status bar's, which are of the picture as shown.

use std::io::Cursor;

use image::metadata::Orientation;
use image::ImageReader;

use super::{Header, Kind, kind};

/// `header`, its size as the picture is shown. The file as `decode` takes it, by what is inside
/// (`inside::real_name`): a HEIC called ".jpg" has the size of a HEIC.
pub fn header_shown(bytes: &[u8], name: &str) -> Option<Header> {
    let name = &*crate::inside::real_name(bytes, name);
    let mut header = super::header(bytes, name)?;
    if quarter(orientation(bytes, name)) {
        header.size.reverse();
    }
    Some(header)
}

/// Whether `o` swaps width and height: 5 to 8 of the EXIF.
pub fn quarter(o: Orientation) -> bool {
    use Orientation::{Rotate90, Rotate90FlipH, Rotate270, Rotate270FlipH};
    matches!(o, Rotate90 | Rotate90FlipH | Rotate270 | Rotate270FlipH)
}

/// The orientation `run` applies to the size `header` gives, each family where its decoder reads it.
fn orientation(bytes: &[u8], name: &str) -> Orientation {
    let read = match kind(name) {
        // libheif's size and a JPEG XL's are already the ones shown, whatever the EXIF says; the others are
        // never turned.
        Some(Kind::Heif | Kind::Jxl | Kind::Svg | Kind::Extra | Kind::Magick) => None,
        Some(Kind::Raw) => crate::raw_meta::shown_orientation(bytes),
        _ => ImageReader::new(Cursor::new(bytes)).with_guessed_format().ok().and_then(|r| super::exif_orientation(&mut r.into_decoder().ok()?).ok()),
    };
    read.unwrap_or(Orientation::NoTransforms)
}

#[cfg(test)]
mod tests;
