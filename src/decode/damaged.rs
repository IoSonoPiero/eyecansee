//! Why a picture was not decoded, for the works on many files (Convert…, Resize…, one PDF), the viewer
//! and Save as…: a file damaged for certain is said in the user's language (`fault::JOB_UNREADABLE`),
//! as a video FFmpeg cannot read, not with the library's text ("Format error decoding Jpeg: I/O errors
//! Not enough bytes…"). Judged once, on the error of whichever reader gave it, not reader by reader.

use std::error::Error;

use image::error::ImageFormatHint;
use image::{ImageError, ImageFormat};

/// Why a picture was not decoded.
#[derive(Debug)]
pub struct Failed {
    /// The reader's own text, or ours (`magick::MISSING`, `pixel_limit`…).
    pub text: String,
    /// The file is damaged for certain: neither a format not read nor a part of EyeCanSee missing.
    pub damaged: bool,
}

impl From<String> for Failed {
    fn from(text: String) -> Self {
        Failed { text, damaged: false }
    }
}

impl From<Failed> for String {
    fn from(e: Failed) -> Self {
        e.text
    }
}

/// What a reader says, for certain, of data that ends too early or is not what it should be: the
/// readers of JPEG and TIFF of `image`, then the one of WebP. The rest of their `ImageError::Decoding`
/// is left as it is: it may be something they do not support, such as a JPEG with 12 bits per colour.
const BROKEN_DATA: [&str; 6] = ["Not enough bytes", "Exhausted data", "Error decoding huffman values", "Error in decoding MCU", "compressed data is corrupt", "Corrupt bitstream"];

impl Failed {
    /// For the viewer and Save as… (VISROV): of a damaged file our words in place of the library's, which
    /// go to the log.
    pub(super) fn said(self) -> String {
        let words = crate::fault::said(crate::fault::JOB_UNREADABLE, "");
        if !self.damaged || self.text == words {
            return self.text;
        }
        log!("damaged: {}", self.text);
        words
    }

    /// The error `e` of the file `bytes`. When in doubt it is not said damaged.
    pub(super) fn of(e: &(dyn Error + Send + Sync + 'static), bytes: &[u8]) -> Self {
        // Not known by its first bytes: it may be a format nobody here reads, under another name.
        let known = image::guess_format(bytes).is_ok() || super::sniff(bytes).is_some();
        Failed { text: e.to_string(), damaged: super::refused_raw(e) || known && (e.downcast_ref().is_some_and(certain) || heif_cut(e)) }
    }
}

/// Whether `e` can only come from a damaged file.
fn certain(e: &ImageError) -> bool {
    match e {
        // The file is all in memory: it ends before its picture does.
        ImageError::IoError(e) => e.kind() == std::io::ErrorKind::UnexpectedEof,
        // PNG and GIF have nothing they do not support among these; the others may.
        ImageError::Decoding(e) if matches!(e.format_hint(), ImageFormatHint::Exact(ImageFormat::Png | ImageFormat::Gif)) => true,
        ImageError::Decoding(e) => e.source().map(ToString::to_string).is_some_and(|why| BROKEN_DATA.iter().any(|w| why.contains(w))),
        _ => false,
    }
}

/// A HEIC or an AVIF that ends before its picture does, as libheif says it.
#[cfg(feature = "heif")]
fn heif_cut(e: &(dyn Error + Send + Sync + 'static)) -> bool {
    use libheif_rs::{HeifError, HeifErrorCode, HeifErrorSubCode};
    e.downcast_ref::<HeifError>().is_some_and(|e| matches!((e.code, e.sub_code), (HeifErrorCode::InvalidInput, HeifErrorSubCode::EndOfData)))
}

#[cfg(not(feature = "heif"))]
fn heif_cut(_: &(dyn Error + Send + Sync + 'static)) -> bool {
    false
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::decode::decode_full_with;

    /// A made-up picture of 160 × 120 pixels, as a file of the format `f`.
    pub(crate) fn made_up(f: ImageFormat) -> Vec<u8> {
        let picture = image::RgbImage::from_fn(160, 120, |x, y| image::Rgb([(x * 7 + y * 13) as u8, (x * y) as u8, (x ^ y) as u8]));
        let mut file = std::io::Cursor::new(Vec::new());
        picture.write_to(&mut file, f).unwrap();
        file.into_inner()
    }

    /// The JPEG `file` cut inside its header: there is nothing of the picture to show.
    pub(crate) fn cut_header(file: &[u8]) -> Vec<u8> {
        let tables = file.windows(2).position(|w| w == [0xFF, 0xC4]).unwrap();
        file[..tables + 10].to_vec()
    }

    /// The made-up JPEG as if it had 12 bits per colour, which `image` does not read.
    pub(crate) fn twelve_bits() -> Vec<u8> {
        let mut file = made_up(ImageFormat::Jpeg);
        let frame = file.windows(2).position(|w| w == [0xFF, 0xC0]).unwrap();
        file[frame + 4] = 12;
        file
    }

    /// The made-up TIFF as if compressed in a way (65000) nobody knows.
    pub(crate) fn unknown_compression() -> Vec<u8> {
        let mut file = made_up(ImageFormat::Tiff);
        let tag = file.windows(8).position(|w| w == [3, 1, 3, 0, 1, 0, 0, 0]).expect("the tag Compression");
        file[tag + 8..tag + 10].copy_from_slice(&65000u16.to_le_bytes());
        file
    }

    fn failed(bytes: &[u8], name: &str) -> Failed {
        decode_full_with(bytes, name, &|_| None).map(|i| i.width()).expect_err(name)
    }

    /// The common formats cut in half (a JPEG inside its header), and a PNG broken in the middle:
    /// damaged, whatever the reader's words.
    #[test]
    fn files_cut_are_damaged() {
        let jpeg = made_up(ImageFormat::Jpeg);
        assert!(failed(&cut_header(&jpeg), "a.jpg").damaged);
        for (f, name) in [(ImageFormat::Png, "a.png"), (ImageFormat::Tiff, "a.tif"), (ImageFormat::Gif, "a.gif"), (ImageFormat::Bmp, "a.bmp"), (ImageFormat::WebP, "a.webp")] {
            let file = made_up(f);
            let e = failed(&file[..file.len() / 2], name);
            assert!(e.damaged, "{name}: {}", e.text);
        }
        let mut png = made_up(ImageFormat::Png);
        let half = png.len() / 2;
        png[half..half + 40].fill(0xFF);
        assert!(failed(&png, "a.png").damaged);
        // Known by its content: under another name too.
        assert!(failed(&png[..half], "a.jpg").damaged);
    }

    /// VISROV: the viewer and Save as…, of a page of a TIFF too, say a damaged photo in the user's
    /// language, without the library's English; of the others the reader's own text, as before.
    #[test]
    fn said_in_the_users_language() {
        use crate::decode::{decode, decode_full, decode_full_noted};
        use crate::i18n::I18n;
        let png = made_up(ImageFormat::Png);
        // Two pages, the first with more rows than it has.
        let mut pages = std::io::Cursor::new(Vec::new());
        let mut encoder = tiff::encoder::TiffEncoder::new(&mut pages).unwrap();
        for _ in 0..2 {
            encoder.write_image::<tiff::encoder::colortype::RGB8>(160, 120, &[90; 160 * 120 * 3]).unwrap();
        }
        let pages = taller(pages.get_ref(), &[ROWS, ROWS_PER_STRIP]);
        let mut errors = vec![("a page", crate::frames::picture(&pages, "a.tif", 0, false).map(|_| ()).unwrap_err())];
        for (name, bytes) in [("a.jpg", cut_header(&made_up(ImageFormat::Jpeg))), ("a.png", png[..png.len() / 2].to_vec())] {
            errors.push((name, decode(&bytes, name).map(|_| ()).unwrap_err()));
            errors.push((name, decode_full_noted(&bytes, name, &|_| None).map(|_| ()).unwrap_err()));
        }
        for (name, e) in errors {
            assert_eq!(I18n::new("en").cannot_load("x", &e), "Cannot open x\nthe file is damaged or cannot be read", "{name}: {e:?}");
            assert_eq!(I18n::new("it").load_error(&e), "il file è rovinato o non si legge", "{name}");
        }
        let _missing = crate::decode::pretend_magick_missing();
        for (name, bytes) in [("a.jpg", twelve_bits()), ("a.tif", unknown_compression()), ("a.jpg", b"made up".to_vec())] {
            let raw = decode_full(&bytes, name).unwrap_err();
            assert!(!raw.contains('\u{1}'), "{raw}");
            assert_eq!([decode(&bytes, name).map(|_| ()), decode_full_noted(&bytes, name, &|_| None).map(|_| ())], [Err(raw.clone()), Err(raw)]);
        }
    }

    const ROWS: u16 = 257;
    const ROWS_PER_STRIP: u16 = 278;

    /// The made-up TIFF `file` with 20000 in each of `tags`.
    fn taller(file: &[u8], tags: &[u16]) -> Vec<u8> {
        let mut file = file.to_vec();
        for tag in tags {
            let head = [&tag.to_le_bytes()[..], &[4, 0, 1, 0, 0, 0]].concat();
            let at = file.windows(8).position(|w| w == head).expect("the tag");
            file[at + 8..at + 12].copy_from_slice(&20_000u32.to_le_bytes());
        }
        file
    }

    /// A TIFF that says many more rows than the file has: the error of its own reader, and the file
    /// never goes to ImageMagick, which asks for the memory of the whole picture first. A TIFF that
    /// the first reader does not know still goes there.
    #[cfg(feature = "magick")]
    #[test]
    fn a_tiff_with_rows_outside_the_file_goes_to_no_other_reader() {
        let let_in = || crate::decode::magick::LET_IN.get();
        let good = made_up(ImageFormat::Tiff);
        let before = let_in();
        for (tags, says, damaged) in [(&[ROWS][..], "nconsistent", false), (&[ROWS, ROWS_PER_STRIP], "failed to fill whole buffer", true)] {
            let file = taller(&good, tags);
            for name in ["a.tif", "a.jpg"] {
                let e = failed(&file, name);
                assert!(e.text.contains(says) && e.damaged == damaged, "{name}: {}, {}", e.text, e.damaged);
            }
        }
        assert_eq!(let_in(), before, "given to ImageMagick");
        failed(&unknown_compression(), "a.tif");
        assert!(let_in() > before);
    }

    /// A grey TIFF made up, 16 pixels wide and of `rows` rows, with two tiles of 16 × 16 in it and
    /// nothing said of the others.
    #[cfg(feature = "magick")]
    fn two_tiles(rows: u32) -> Vec<u8> {
        const SHORT: u16 = 3;
        const LONG: u16 = 4;
        // The directory from 8 to 134, the addresses and the lengths of the tiles, the tiles.
        let entries = [(256, LONG, 1, 16), (257, LONG, 1, rows), (258, SHORT, 1, 8), (259, SHORT, 1, 1), (262, SHORT, 1, 1), (277, SHORT, 1, 1), (322, LONG, 1, 16), (323, LONG, 1, 16), (324, LONG, 2, 134), (325, LONG, 2, 142)];
        let entries: Vec<u8> = entries.iter().flat_map(|&(tag, kind, count, v): &(u16, u16, u32, u32)| [&tag.to_le_bytes()[..], &kind.to_le_bytes(), &count.to_le_bytes(), &v.to_le_bytes()].concat()).collect();
        let tiles: Vec<u8> = [150u32, 406, 256, 256].iter().flat_map(|v| v.to_le_bytes()).collect();
        [&b"II*\0\x08\0\0\0\x0A\0"[..], &entries, &[0; 4], &tiles, &[90; 512]].concat()
    }

    /// TIFFRAW: the same for one in tiles, and under the name of a RAW photo; a whole one opens there.
    #[cfg(feature = "magick")]
    #[test]
    fn a_damaged_tiff_named_as_a_raw_or_in_tiles_goes_to_no_other_reader() {
        let strips = made_up(ImageFormat::Tiff);
        let taller = taller(&strips, &[ROWS, ROWS_PER_STRIP]);
        for (whole, size) in [(strips, (160, 120)), (two_tiles(32), (16, 32))] {
            for name in ["a.tif", "a.dng", "a.nef"] {
                let picture = decode_full_with(&whole, name, &|_| None).unwrap_or_else(|e| panic!("{name}: {}", e.text));
                assert_eq!((picture.width(), picture.height()), size, "{name}");
            }
        }
        let given = |file: &[u8], name: &str| {
            let before = crate::decode::magick::LET_IN.get();
            failed(file, name);
            crate::decode::magick::LET_IN.get() - before
        };
        let tiles = two_tiles(8000);
        let all = [(&taller, "a.dng"), (&taller, "a.nef"), (&tiles, "a.tif"), (&tiles, "a.dng"), (&tiles, "a.nef")].map(|(file, name)| given(file, name));
        assert_eq!(all, [0; 5], "given to ImageMagick");
    }

    /// TIFFRAW: ImageMagick shows nothing of a TIFF one of whose tiles says it has no bytes, so nothing is lost by not
    /// giving it one (`rows_outside`): an ImageMagick that shows the other tiles fails here.
    #[cfg(feature = "magick")]
    #[test]
    fn a_tile_of_no_bytes_is_an_error_for_imagemagick_too() {
        let whole = two_tiles(32);
        assert!(crate::decode::magick::magick(&whole, None).is_ok());
        // The two lengths are at 142 and 146, the addresses 8 bytes before.
        for (tile, nowhere) in [(0, false), (0, true), (1, false), (1, true)] {
            let mut file = whole.clone();
            file[142 + 4 * tile..][..4].fill(0);
            if nowhere {
                file[134 + 4 * tile..][..4].fill(0);
            }
            assert!(crate::tiff_file::rewrite::rows_outside(&file));
            assert!(crate::decode::magick::magick(&file, None).is_err(), "tile {tile}, no address {nowhere}: opened");
        }
    }

    /// TIFFRAW: the first reader does not ask for the memory of a picture whose rows are not in the file:
    /// here 9.6 MB, for 20000 rows said by a file of 58 KB.
    #[test]
    fn a_tiff_with_rows_outside_the_file_takes_no_memory() {
        let file = taller(&made_up(ImageFormat::Tiff), &[ROWS, ROWS_PER_STRIP]);
        let (read, most) = crate::test_alloc::peak(|| crate::decode::with_image(&file, "a.tif").is_ok());
        assert!(!read && most < 1 << 20, "{most} bytes held, read {read}");
    }

    #[cfg(feature = "heif")]
    #[test]
    fn an_avif_cut_is_damaged() {
        let picture = image::load_from_memory(&made_up(ImageFormat::Png)).unwrap();
        let o = crate::encode::Options { format: crate::encode::Format::Avif, ..Default::default() };
        let file = crate::encode::Original::with_meta(picture, &[]).encode(&o).unwrap();
        let e = failed(&file[..file.len() / 2], "a.avif");
        assert!(e.damaged, "{}", e.text);
    }

    /// What is not damaged, or may not be: with ImageMagick missing, so that nothing else reads it.
    #[test]
    fn the_others_are_not_damaged() {
        let _missing = crate::decode::pretend_magick_missing();
        let large = crate::decode::tests::audit_png(60000, 60000);
        for (what, bytes, name) in [
            ("12 bits per colour", twelve_bits(), "a.jpg"),
            ("a compression nobody knows", unknown_compression(), "a.tif"),
            ("a text called .jpg", b"made up".to_vec(), "a.jpg"),
            ("a text called .png", b"made up".to_vec(), "a.png"),
            ("too large", large, "a.png"),
            ("a RAW photo of zeros", vec![0; 4096], "a.cr3"),
            ("a format only ImageMagick reads", b"id=ImageMagick made up".to_vec(), "a.miff"),
        ] {
            let e = failed(&bytes, name);
            assert!(!e.damaged, "{what}: {}", e.text);
        }
    }
}
