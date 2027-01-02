//! A picture file whose end is missing and that opens all the same, with the part there is: a JPEG XL
//! (JXLTRONCO) or a JPEG (VISROV). The others written here (HEIC, AVIF, TIFF, PNG) do not open.

/// Whether the end of the picture is missing from `bytes`, a JPEG XL or a JPEG: of an animation the first
/// image, the one that is read. What follows the picture does not count, missing or added. `false` for
/// the other formats and for a file that does not open.
pub(crate) fn end_missing(bytes: &[u8]) -> bool {
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) { jpeg(bytes) } else { jpeg_xl(bytes) }
}

/// `end_missing` of a JPEG. One that gets to the mark of its end is whole; of one without it, which some
/// cameras leave out, libjpeg-turbo says whether the picture ends before its last row. In doubt, whole.
fn jpeg(bytes: &[u8]) -> bool {
    if jpeg_mark(bytes) {
        return false;
    }
    // The zeros of a copy that stopped are not the picture's; the last byte of it may be one.
    let end = bytes.iter().rposition(|b| *b != 0).map_or(0, |last| last + 1);
    let mut file = bytes[..end].to_vec();
    if file.ends_with(&[0xFF]) {
        file.push(0);
    }
    file.extend([0xFF, 0xD9]);
    let mut passes = false;
    let mut read = || {
        let mut reader = turbojpeg::Decompressor::new()?;
        // As `jpeg_scaled_sized`: against passes without end.
        reader.set_scan_limit(500)?;
        let header = reader.read_header(&file)?;
        passes = header.is_progressive;
        let eighth = turbojpeg::ScalingFactor::ONE_EIGHTH;
        reader.set_scaling_factor(if header.is_lossless { turbojpeg::ScalingFactor::ONE } else { eighth })?;
        let size = header.scaled(reader.scaling_factor());
        let inks = matches!(header.colorspace, turbojpeg::Colorspace::CMYK | turbojpeg::Colorspace::YCCK);
        let format = if inks { turbojpeg::PixelFormat::CMYK } else { turbojpeg::PixelFormat::RGB };
        let pitch = size.width * format.size();
        reader.decompress(&file, turbojpeg::Image { pixels: &mut vec![0; pitch * size.height][..], width: size.width, pitch, height: size.height, format })
    };
    let Err(e) = read() else { return false };
    let says = |why: &str| e.to_string().contains(why);
    // Its words when it runs out of data, and then at each restart mark it does not find. One in passes may
    // end in what comes between two of them, which it then says in many ways: all but that of bytes after
    // the picture. Where a pass has just ended nothing tells.
    says("premature end of data segment") || says("instead of RST") || passes && !says("extraneous bytes")
}

/// Whether the JPEG `bytes` gets to the mark of its end (FF D9): not that of a thumbnail, inside a segment.
fn jpeg_mark(bytes: &[u8]) -> bool {
    let mut at = 2;
    while let Some(next) = bytes.get(at..).and_then(|rest| rest.windows(2).position(|w| w[0] == 0xFF && !matches!(w[1], 0 | 1 | 0xD0..=0xD8 | 0xFF))) {
        let mark = at + next + 1;
        if bytes[mark] == 0xD9 {
            return true;
        }
        let Some(&[high, low]) = bytes.get(mark + 1..mark + 3) else { return false };
        at = mark + 1 + usize::from(u16::from_be_bytes([high, low]));
    }
    false
}

/// `end_missing` of a JPEG XL.
fn jpeg_xl(bytes: &[u8]) -> bool {
    use jxl_oxide::{InitializeResult, JxlImage};
    if !(bytes.starts_with(b"\0\0\0\x0CJXL ") || bytes.starts_with(&[0xFF, 0x0A])) {
        return false;
    }
    // Only the headers are read here, and where each part of the picture ends.
    let mut file = JxlImage::builder().build_uninit();
    match file.feed_bytes(bytes).and_then(|_| file.try_init()) {
        Ok(InitializeResult::Initialized(image)) => image.num_loaded_keyframes() == 0,
        _ => false,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::end_missing;

    /// A made-up gradient of 300 × 40 pixels, in two groups (ImageMagick 7.1.2, libjxl 0.11.2).
    #[rustfmt::skip]
    pub(crate) const GRADIENT: [u8; 252] = [
        0xFF, 0x0A, 0x38, 0x01, 0x56, 0xE2, 0x27, 0x13, 0x00, 0x14, 0x48, 0x00, 0xB4, 0xC0, 0x13, 0xC8, 0x80, 0x0A, 0x40, 0x00, 0x21, 0x6B, 0x15, 0x00,
        0x80, 0x0A, 0x95, 0x51, 0xC6, 0x0D, 0x5E, 0xCE, 0xF5, 0x7C, 0xF9, 0xA1, 0xC3, 0x62, 0xDA, 0xC6, 0x75, 0x86, 0xB6, 0xDA, 0xB6, 0xB0, 0x84, 0x12,
        0xD3, 0xCD, 0x37, 0x3A, 0x61, 0x78, 0x20, 0x21, 0x61, 0x02, 0x80, 0x9A, 0x49, 0x1E, 0x79, 0x33, 0x96, 0x8D, 0x20, 0x65, 0x00, 0x80, 0x66, 0x17,
        0x6A, 0xE3, 0xE4, 0xB6, 0xAC, 0x1E, 0xEF, 0x61, 0x25, 0xCE, 0x7F, 0x88, 0xA1, 0x00, 0x0A, 0xE1, 0x90, 0x5B, 0x04, 0x4B, 0x40, 0xE7, 0x0F, 0x04,
        0x70, 0x66, 0x6D, 0xB9, 0x36, 0x89, 0xDE, 0x8B, 0xCF, 0x48, 0x80, 0xC1, 0x80, 0x20, 0x10, 0x87, 0x27, 0x60, 0x82, 0x28, 0x0C, 0x0C, 0xE2, 0x18,
        0x82, 0xC2, 0x33, 0x35, 0x8B, 0x07, 0x0B, 0x8C, 0xE1, 0x3F, 0xC6, 0x8A, 0xD9, 0x84, 0x39, 0x1E, 0x2D, 0x48, 0xB6, 0x4A, 0xB4, 0x28, 0xA4, 0xEF,
        0x09, 0x14, 0x21, 0xFE, 0xFF, 0x43, 0xA2, 0x0E, 0x00, 0x80, 0xC0, 0xD4, 0xC1, 0x38, 0x36, 0xF7, 0xDB, 0xF1, 0x99, 0x51, 0x8D, 0xE8, 0x0D, 0x17,
        0x99, 0x7C, 0x12, 0xF0, 0x1A, 0x49, 0x41, 0x41, 0x41, 0x81, 0x83, 0xE5, 0xD8, 0x98, 0x31, 0x46, 0x15, 0xA8, 0x62, 0x8C, 0xB1, 0x45, 0x88, 0x88,
        0x08, 0x43, 0x1F, 0x73, 0x26, 0x00, 0x24, 0xB4, 0x69, 0x4B, 0xE9, 0x2B, 0x1C, 0x3F, 0x7B, 0xAD, 0xE2, 0x27, 0xDC, 0x97, 0x9D, 0x65, 0x03, 0x18,
        0x17, 0xE3, 0x2E, 0x1A, 0x16, 0x17, 0x1C, 0x4C, 0xD6, 0x69, 0xF3, 0x81, 0x36, 0x97, 0x6E, 0x90, 0xC9, 0x23, 0xE0, 0xC6, 0x39, 0x91, 0x01, 0x00,
        0xB2, 0xA2, 0xE4, 0x8D, 0x8E, 0x04, 0x93, 0x9A, 0x79, 0x28, 0x00, 0x19,
    ];
    /// The start of a made-up animation of 16 × 8 pixels, and one of its images (FFmpeg, libjxl).
    const MOVING: [u8; 8] = [0xFF, 0x0A, 0xC1, 0x05, 0x01, 0xD8, 0x13, 0x00];
    #[rustfmt::skip]
    const IMAGE: [u8; 79] = [
        0x4C, 0x80, 0x80, 0x02, 0x00, 0x1C, 0x01, 0xB5, 0x9F, 0x20, 0x00, 0x00, 0x15, 0x2A, 0xA3, 0x8C, 0x1B, 0xBC, 0x9C, 0xEB, 0xF9, 0xF2, 0x43, 0x87,
        0xC5, 0xB4, 0x8D, 0xEB, 0x0C, 0x6D, 0xB5, 0x6D, 0x61, 0x09, 0x63, 0xB3, 0x3D, 0x17, 0x0A, 0x06, 0x09, 0x01, 0x70, 0x11, 0x15, 0xC5, 0x18, 0x23,
        0xC9, 0x91, 0xA4, 0x5E, 0x0C, 0xF0, 0x07, 0xF3, 0x6F, 0x00, 0x2B, 0x21, 0x26, 0x58, 0x02, 0x28, 0x42, 0x06, 0x20, 0x60, 0x18, 0x1F, 0xC4, 0x00,
        0x00, 0x10, 0x79, 0xAB, 0x92, 0x04, 0x00,
    ];

    /// How many of `GRADIENT`'s bytes open as a picture though the others are missing.
    pub(crate) fn opens_cut() -> usize {
        (GRADIENT.len() / 2..GRADIENT.len()).find(|&n| crate::decode::decode_full(&GRADIENT[..n], "a.jxl").is_ok()).expect("no part of it opens")
    }

    /// An ISO box of `kind` around `content`.
    fn boxed(kind: &[u8; 4], content: &[u8]) -> Vec<u8> {
        [&((content.len() + 8) as u32).to_be_bytes()[..], kind, content].concat()
    }

    /// The made-up picture of `damaged` as a JPEG of each kind: plain, in several passes (progressive), in
    /// the four colours of a print.
    fn jpegs() -> [(&'static str, Vec<u8>); 3] {
        let plain = crate::decode::damaged::tests::made_up(image::ImageFormat::Jpeg);
        let picture = image::load_from_memory(&plain).unwrap();
        let inks = picture.to_rgba8();
        let o = crate::encode::Options { format: crate::encode::Format::Jpeg, progressive: true, ..Default::default() };
        let passes = crate::encode::Original::with_meta(picture, &[]).encode(&o).unwrap();
        assert!(turbojpeg::read_header(&passes).unwrap().is_progressive);
        let inks = turbojpeg::Image { pixels: inks.as_raw().as_slice(), width: 160, pitch: 640, height: 120, format: turbojpeg::PixelFormat::CMYK };
        [("plain", plain), ("in passes", passes), ("four colours", turbojpeg::Compressor::new().unwrap().compress_to_vec(inks).unwrap())]
    }

    /// VISROV: cut anywhere, a JPEG that still opens is told; also with a whole thumbnail in it, or with
    /// zeros where the rest was to go.
    #[test]
    fn a_jpeg_without_its_end_is_told() {
        for (what, file) in jpegs() {
            let opens = |b: &[u8]| crate::decode::decode_full(b, "a.jpg").is_ok();
            // Not where a pass has just ended, which nothing tells.
            let between = |n: usize| file[n - 4..n + 4].windows(2).any(|w| w[0] == 0xFF && w[1] >= 0xC0);
            let cut: Vec<&[u8]> = (1..40).map(|n| (file.len() - 8) * n / 39).filter(|n| !between(*n)).map(|n| &file[..n]).filter(|b| opens(b)).collect();
            assert!(cut.len() > 10, "{what}: {} open", cut.len());
            for b in &cut {
                assert!(end_missing(b), "{what}: {} bytes of {}", b.len(), file.len());
            }
            let half = cut[cut.len() / 2];
            let thumb = &file[..];
            let holding = [&half[..2], &[0xFF, 0xE1], &(thumb.len() as u16 + 2).to_be_bytes(), thumb, &half[2..]].concat();
            let zeros = [half, &[0; 4096]].concat();
            for b in [holding, zeros] {
                assert!(opens(&b) && end_missing(&b), "{what}: {} bytes", b.len());
            }
        }
    }

    /// VISROV: nothing is told of a whole JPEG: without the mark of its end, which some cameras leave out,
    /// or with zeros or other bytes after it or in its place, nor of one followed by another that is cut.
    #[test]
    fn a_whole_jpeg_is_not_told() {
        for (what, file) in jpegs() {
            let bare = &file[..file.len() - 2];
            let after = |start: &[u8], more: &[u8]| [start, more].concat();
            let all = [
                ("whole", file.clone()),
                ("no mark", bare.to_vec()),
                ("half a mark", file[..file.len() - 1].to_vec()),
                ("zeros for the mark", after(bare, &[0; 300])),
                ("zeros after", after(&file, &[0; 300])),
                ("bytes after", after(&file, b"made up, \xFF\xE1\xFF\xFF")),
                ("bytes for the mark", after(bare, b"made-up bytes of a camera")),
                ("another, cut", after(&file, &file[..file.len() / 2])),
            ];
            for (how, b) in all {
                assert!(!end_missing(&b), "{what}, {how}");
            }
        }
        assert!(!end_missing(b"\xFF\xD8\xFF") && !end_missing(b"\xFF\xD8\xFF\xE0 made up, not a picture"));
    }

    /// JXLTRONCO: cut anywhere, a JPEG XL that still opens is told; whole, it is not: bare or in its
    /// container, with more after it, with a box after it cut, an animation cut after its first image.
    #[test]
    fn a_jpeg_xl_without_its_end_is_told() {
        let opens = |b: &[u8]| crate::decode::decode_full(b, "a.jxl").is_ok();
        let said: Vec<usize> = (opens_cut()..GRADIENT.len()).filter(|&n| opens(&GRADIENT[..n])).collect();
        for n in &said {
            assert!(end_missing(&GRADIENT[..*n]), "{n} bytes of {}", GRADIENT.len());
        }
        let start = [&b"\0\0\0\x0CJXL \r\n\x87\n"[..], &boxed(b"ftyp", b"jxl \0\0\0\0jxl ")].concat();
        let (one, two) = GRADIENT.split_at(100);
        let parts = [&start[..], &boxed(b"jxlp", &[&[0; 4], one].concat()), &boxed(b"xml ", b"made up"), &boxed(b"jxlp", &[&[0x80, 0, 0, 1], two].concat())].concat();
        let boxes = [&start[..], &boxed(b"jxlc", &GRADIENT)].concat();
        let after = [&boxes[..], &boxed(b"xml ", &[b' '; 40])[..20]].concat();
        let more = [&GRADIENT[..], b"made-up bytes after the picture"].concat();
        let first = [&MOVING[..], &IMAGE, &IMAGE[..30]].concat();
        for (what, whole) in [("bare", &GRADIENT[..]), ("in a box", &boxes), ("in two", &parts), ("a box after it cut", &after), ("more after it", &more), ("the first image whole", &first)] {
            assert!(opens(whole) && !end_missing(whole), "{what}");
        }
        let cut = &parts[..parts.len() - (GRADIENT.len() - said[0])];
        assert!(opens(cut) && end_missing(cut), "in two, cut");
        assert!(!end_missing(b"made up, not a picture"));
    }
}
