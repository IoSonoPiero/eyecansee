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
/// several pages, or of one with its thumbnail or its mask beside it. One of a plain picture is
/// encoded again, as it always was.
pub(crate) fn in_pages(bytes: &[u8], name: &str) -> bool {
    tiff_file::is_tiff(bytes) && Format::of_file(&crate::inside::real_name(bytes, name)) == Some(Format::Tiff) && !super::can_turn_in_place(bytes, name)
}

/// The file with the page `only` (from 0) turned, or with all of them.
pub(crate) fn turned(bytes: &[u8], turn: Turn, only: Option<usize>) -> Result<Vec<u8>, Error> {
    rewrite::turn(bytes, turn, only)
}

/// Whether the file `path` is still the one whose SHA-256 is `seen`: asked after the question of a
/// save, before writing.
pub(crate) async fn still(op: &Store, path: &str, seen: [u8; 32]) -> Result<bool, source::Error> {
    Ok(sha256(&crate::open_copy::read(op, path).await?) == seen)
}

#[cfg(test)]
pub(crate) mod tests;
