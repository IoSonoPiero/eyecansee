//! The TIFFs that say more rows than their file has: not for ImageMagick, which asks for the memory of
//! the whole picture before it says so.

use super::*;

/// Is `bytes`, read as the `kind` its name says, a TIFF whose rows are not in the file? ImageMagick
/// asks for the memory of the whole picture before it says so. Not a camera's RAW photo: its first
/// picture is only a small one.
pub(super) fn rows_missing(kind: Kind, bytes: &[u8]) -> bool {
    crate::tiff_file::rewrite::rows_outside(bytes) && (kind != Kind::Raw || !crate::inside::raw_tiff(bytes))
}
