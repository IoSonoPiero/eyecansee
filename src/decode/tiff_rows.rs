//! The TIFFs that say more rows than their file has: not for ImageMagick, which asks for the memory of
//! the whole picture before it says so.

use super::*;

/// Is `bytes`, read as the `kind` its name says, a TIFF whose rows are not in the file? ImageMagick
/// asks for the memory of the whole picture before it says so. Not a camera's RAW photo: its first
/// picture is only a small one.
pub(super) fn rows_missing(kind: Kind, bytes: &[u8]) -> bool {
    (kind != Kind::Raw || !crate::inside::raw_tiff(bytes)) && (crate::tiff_file::rewrite::rows_outside(bytes) || ends_early(bytes))
}

/// Do the compressed rows of the TIFF `bytes` end before those it says? Nothing in the file tells: its own
/// reader, which stops there, holding only what it has read. Of the ways to compress that ImageMagick
/// gives an error for too, after asking for all the memory: of a JPEG or a fax it shows what there is.
fn ends_early(bytes: &[u8]) -> bool {
    /// LZW, Deflate by its two numbers, PackBits.
    const WAYS: [u16; 4] = [5, 8, 32946, 32773];
    let way = tiff::decoder::Decoder::new(Cursor::new(bytes)).and_then(|mut d| d.get_tag(tiff::tags::Tag::Compression)).and_then(|v| v.into_u16());
    let short = |e: &image::ImageError| matches!(e, image::ImageError::IoError(e) if e.kind() == std::io::ErrorKind::UnexpectedEof);
    way.is_ok_and(|way| WAYS.contains(&way)) && with_image(bytes, "").is_err_and(|e| e.downcast_ref().is_some_and(short))
}

#[cfg(all(test, feature = "magick"))]
mod tests {
    use tiff::encoder::{Compression, DeflateLevel, TiffEncoder, colortype::RGB8};

    use crate::decode::decode_full_with;

    /// The ways a TIFF is compressed in that `image` reads and ImageMagick refuses when cut short.
    const WAYS: [(&str, Compression); 3] = [("LZW", Compression::Lzw), ("Deflate", Compression::Deflate(DeflateLevel::Fast)), ("PackBits", Compression::Packbits)];

    /// A made-up TIFF of 160 × 120 pixels, all in one strip.
    fn one_strip(way: Compression) -> Vec<u8> {
        let pixels: Vec<u8> = (0..160 * 120 * 3u32).map(|i| (i * i / 128) as u8).collect();
        let mut file = std::io::Cursor::new(Vec::new());
        let mut encoder = TiffEncoder::new(&mut file).unwrap().with_compression(way);
        let mut picture = encoder.new_image::<RGB8>(160, 120).unwrap();
        picture.rows_per_strip(120).unwrap();
        picture.write_data(&pixels).unwrap();
        file.into_inner()
    }

    /// `file` as if it had `rows` rows, in one strip.
    fn taller(mut file: Vec<u8>, rows: u32) -> Vec<u8> {
        for tag in [257u16, 278] {
            let at = (0..file.len() - 12).find(|&i| file[i..i + 2] == tag.to_le_bytes() && file[i + 4..i + 8] == [1, 0, 0, 0] && file[i + 8..i + 12] == 120u32.to_le_bytes()).expect("the tag");
            file[at + 2..at + 4].copy_from_slice(&4u16.to_le_bytes());
            file[at + 8..at + 12].copy_from_slice(&rows.to_le_bytes());
        }
        file
    }

    /// TIFFSTRISCIA: a compressed strip that ends before the rows the TIFF says (here 20000 of 120, or
    /// one more), or is cut, is damaged for its own reader, which stops there, and the file goes to no other,
    /// under any name; a whole one opens.
    #[test]
    fn a_compressed_strip_that_ends_early_goes_to_no_other_reader() {
        let given = |file: &[u8], name: &str| {
            let before = crate::decode::magick::LET_IN.get();
            let e = decode_full_with(file, name, &|_| None).map(|i| i.width()).expect_err(name);
            (crate::decode::magick::LET_IN.get() - before, e.damaged || name != "a.tif")
        };
        let mut wrong = Vec::new();
        for (by, way) in WAYS {
            let whole = one_strip(way);
            let picture = decode_full_with(&whole, "a.tif", &|_| None).unwrap_or_else(|e| panic!("{by}: {}", e.text));
            assert_eq!((picture.width(), picture.height()), (160, 120));
            for (what, file) in [("20000 rows", taller(whole.clone(), 20_000)), ("a row more", taller(whole.clone(), 121))] {
                for name in ["a.tif", "a.jpg", "a.dng"] {
                    wrong.extend(Some(given(&file, name)).filter(|got| *got != (0, true)).map(|got| format!("{by}, {what}, {name}: {got:?}")));
                }
            }
        }
        assert!(wrong.is_empty(), "given to ImageMagick, or not said damaged: {wrong:#?}");
        // Another way to compress, which it does not read: still tried there.
        assert!(given(&crate::decode::damaged::tests::unknown_compression(), "a.tif").0 > 0);
    }
}
