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
    let eof = |e: &image::ImageError| matches!(e, image::ImageError::IoError(e) if e.kind() == std::io::ErrorKind::UnexpectedEof);
    let short = |bytes: &[u8]| with_image(bytes, "").is_err_and(|e| e.downcast_ref().is_some_and(eof));
    // One strip that says 0 bytes may be whole: ImageMagick reads it up to the end of the file.
    way.is_ok_and(|way| WAYS.contains(&way)) && short(bytes) && crate::tiff_file::strip_to_the_end(bytes).is_none_or(|whole| short(&whole))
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

    /// One strip said to be of 0 bytes, as some old programs wrote it, and whole: it opens, by ImageMagick, which reads up to
    /// the end of the file. With fewer rows than said it is not given to it, as any other.
    #[test]
    fn a_strip_said_to_be_of_0_bytes_opens_when_it_is_whole() {
        let no_count = |mut file: Vec<u8>| {
            let at = (0..file.len() - 12).find(|&i| file[i..i + 8] == [23, 1, 4, 0, 1, 0, 0, 0]).expect("the tag StripByteCounts");
            file[at + 8..at + 12].fill(0);
            file
        };
        let opened = |file: &[u8]| decode_full_with(file, "a.tif", &|_| None).map(|i| i.to_rgb8()).map_err(|e| e.text);
        for (by, way) in WAYS {
            let whole = opened(&no_count(one_strip(way)));
            assert!(whole.is_ok() && whole == opened(&one_strip(way)), "{by}: {:?}", whole.err());
            let before = crate::decode::magick::LET_IN.get();
            assert!(opened(&no_count(taller(one_strip(way), 20_000))).is_err(), "{by}");
            // Its own reader says another error of an empty Deflate strip, and it goes there as ever.
            assert!(by == "Deflate" || crate::decode::magick::LET_IN.get() == before, "{by}: given to ImageMagick");
        }
    }

    /// Every TIFF under `EYECANSEE_SAMPLES`, a RAW photo too, told by its first bytes: one line each, whether it opens now,
    /// and when `ends_early` keeps it from ImageMagick, whether that opened it before. None may be lost so.
    #[test]
    #[ignore = "files of your own: EYECANSEE_SAMPLES"]
    fn tiffs_no_longer_given_to_imagemagick_live() {
        let root = std::path::PathBuf::from(std::env::var("EYECANSEE_SAMPLES").expect("EYECANSEE_SAMPLES not set"));
        let (mut files, mut dirs) = (Vec::new(), vec![root.clone()]);
        while let Some(dir) = dirs.pop() {
            for path in std::fs::read_dir(dir).unwrap().map(|f| f.unwrap().path()) {
                if path.is_dir() { dirs.push(path) } else { files.push(path) }
            }
        }
        files.sort();
        let (mut seen, mut lost) = (0, Vec::new());
        for path in files {
            let mut start = [0; 4];
            let read = std::fs::File::open(&path).and_then(|mut f| std::io::Read::read_exact(&mut f, &mut start));
            if read.is_err() || ![b"II*\0", b"MM\0*", b"II+\0", b"MM\0+"].contains(&&start) {
                continue;
            }
            seen += 1;
            let (bytes, name) = (std::fs::read(&path).unwrap(), path.strip_prefix(&root).unwrap().to_string_lossy().into_owned());
            let size = |r: std::result::Result<image::DynamicImage, String>| r.map(|i| (i.width(), i.height()));
            let now = size(decode_full_with(&bytes, &name, &|_| None).map_err(|e| e.text));
            let kept = super::rows_missing(super::kind(&name).unwrap_or(super::Kind::Image), &bytes) && !crate::tiff_file::rewrite::rows_outside(&bytes);
            let before = (kept && now.is_err()).then(|| size(super::magick(&bytes, None).map_err(|e| e.to_string())));
            println!("TIFF {name}\tnow {now:?}\tImageMagick before {before:?}");
            lost.extend(before.and_then(|b| b.ok()).map(|_| name));
        }
        println!("TIFF: {seen} files, {} lost", lost.len());
        assert!(seen > 0 && lost.is_empty(), "{seen} seen, opened by ImageMagick before and not now: {lost:#?}");
    }
}
