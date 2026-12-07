//! The chunks of a PNG, walked by their lengths: the bytes "IDAT" may be inside an EXIF, a
//! profile or a text before the image data (#219). One walk for `density` and `meta_write` (up
//! to the image data) and `texts` (up to IEND). `edit::animated` reads only the start of a file,
//! where the data of a chunk are often not all there, and `meta_read::png` reads in pieces: those
//! two walk on their own (audit 17/11, 3.17).

/// Every chunk from the eighth byte on (the signature is not looked at): where it starts, its
/// kind and its data. The walk ends at a chunk whose data go past the bytes; its checksum is not
/// needed.
pub(crate) fn walk(png: &[u8]) -> impl Iterator<Item = (usize, &[u8], &[u8])> {
    let mut i = 8;
    std::iter::from_fn(move || {
        let head = png.get(i..i + 8)?;
        let len = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as usize;
        let data = png.get(i + 8..i + 8 + len)?;
        let chunk = (i, &head[4..], data);
        i += 12 + len;
        Some(chunk)
    })
}

/// The chunks of a PNG up to its first IDAT (included): where each starts, its kind and data.
/// None without the PNG signature.
pub(crate) fn up_to_pixels(png: &[u8]) -> Vec<(usize, &[u8], &[u8])> {
    let mut v = Vec::new();
    if !png.starts_with(b"\x89PNG\r\n\x1a\n") {
        return v;
    }
    for chunk in walk(png) {
        let pixels = chunk.1 == b"IDAT";
        v.push(chunk);
        if pixels {
            break;
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The chunks up to the first IDAT, that one included, each with its start: none without the
    /// signature; a chunk longer than the file ends the list; without an IDAT, every chunk, those
    /// after IEND too.
    #[test]
    fn up_to_the_pixels() {
        let chunk = |kind: &[u8; 4], data: &[u8]| {
            let mut c = Vec::new();
            crate::meta_write::chunk(&mut c, kind, data);
            c
        };
        let sig = b"\x89PNG\r\n\x1a\n".as_slice();
        let kinds = |b: &[u8]| up_to_pixels(b).into_iter().map(|(at, kind, data)| (at, kind.to_vec(), data.len())).collect::<Vec<_>>();
        let png = [sig, &chunk(b"IHDR", &[0; 13]), &chunk(b"tEXt", b"a\0b"), &chunk(b"IDAT", b"xy"), &chunk(b"tEXt", b"c\0d"), &chunk(b"IEND", b"")].concat();
        assert_eq!(kinds(&png), [(8, b"IHDR".to_vec(), 13), (33, b"tEXt".to_vec(), 3), (48, b"IDAT".to_vec(), 2)]);
        assert_eq!(kinds(&png[1..]), []);
        assert_eq!(kinds(&png[..48 + 9]), [(8, b"IHDR".to_vec(), 13), (33, b"tEXt".to_vec(), 3)], "IDAT cut in its data");
        assert_eq!(kinds(&png[..48 + 10]), [(8, b"IHDR".to_vec(), 13), (33, b"tEXt".to_vec(), 3), (48, b"IDAT".to_vec(), 2)], "IDAT without its checksum");
        let none = [sig, &chunk(b"IHDR", &[0; 13]), &chunk(b"IEND", b""), &chunk(b"tEXt", b"e\0f")].concat();
        assert_eq!(kinds(&none), [(8, b"IHDR".to_vec(), 13), (33, b"IEND".to_vec(), 0), (45, b"tEXt".to_vec(), 3)]);
        let long = [sig, &chunk(b"IHDR", &[0; 13]), &[0xFF, 0xFF, 0xFF, 0xFF], b"tEXt", b"short"].concat();
        assert_eq!(kinds(&long), [(8, b"IHDR".to_vec(), 13)]);
        assert_eq!(kinds(sig), []);
    }
}
