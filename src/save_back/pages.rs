//! The turn of a TIFF that is more than one plain picture (#439): the Orientation tag of the page
//! (of every page, from the grid) over the one it has, nothing decoded, the data of every page as
//! they were. `can_turn_in_place` stays "no" for these files: what asks it goes on to write a
//! single picture, the first.

use crate::encode::Format;
use crate::source::{self, Store};
use crate::tiff_file::mark::sha256;
use crate::tiff_file::{self, Error, rewrite};
use crate::transform::Turn;

/// Whether the file `bytes` called `name` is turned by its pages: a TIFF, whatever its name, of
/// several pages, or of one with its thumbnail or its mask beside it. One of a plain picture goes
/// with the other formats, which decode it first (`plain_turned`).
pub(crate) fn in_pages(bytes: &[u8], name: &str) -> bool {
    tiff_file::is_tiff(bytes) && Format::of_file(&crate::inside::real_name(bytes, name)) == Some(Format::Tiff) && !super::can_turn_in_place(bytes, name)
}

/// The file with the page `only` (from 0) turned, or with all of them.
pub(crate) fn turned(bytes: &[u8], turn: Turn, only: Option<usize>) -> Result<Vec<u8>, Error> {
    rewrite::turn(bytes, turn, only)
}

/// The TIFF of one plain picture `bytes` turned as the pages are, not compressed again (TIFF1). None
/// for what is encoded again instead: another format, a TIFF whose data cannot be moved, one with
/// the tags of a panorama, which a turn can make false (`xmp_pano`).
pub(crate) fn plain_turned(bytes: &[u8], name: &str, turn: Turn) -> Option<Vec<u8>> {
    if Format::of_file(name) != Some(Format::Tiff) || !super::can_turn_in_place(bytes, name) {
        return None;
    }
    if crate::meta_write::read(bytes, None).xmp.is_some_and(|x| crate::xmp_pano::has(&x)) {
        return None;
    }
    turned(bytes, turn, None).inspect_err(|e| log!("a TIFF turned by encoding it again: {e:?}")).ok()
}

/// What is said when the file is no longer the one a save was made from, and nothing is written (the
/// text id). Its pages are named only when it has `several`: a photo has none.
pub(crate) fn changed(several: bool) -> &'static str {
    if several { "save-file-changed" } else { "save-changed-meanwhile" }
}

/// Whether the file `path` is still the one whose SHA-256 is `seen`: asked after the question of a
/// save, before writing. The copy kept of it answers while the file has its size and its date
/// (`open_copy::kept`).
pub(crate) async fn still(op: &Store, path: &str, seen: [u8; 32]) -> Result<bool, source::Error> {
    Ok(sha256(&crate::open_copy::read(op, path).await?) == seen)
}

#[cfg(test)]
pub(crate) mod tests;
