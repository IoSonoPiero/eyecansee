//! Metadata a file has and that cannot be read, so that a new file made from it goes without: an XMP
//! written as text in a TIFF or tied to no picture in a HEIC or an AVIF, an EXIF that is not one. Asked
//! once what can be read was (`encode::Original`), to say it before saving (METMUTI).

use std::io::Cursor;

use tiff::decoder::Decoder;
use tiff::tags::Tag;

use crate::binary::{u16_at, u32_at};
use crate::meta::{jxl_exif_reads, lenient};

/// Whether `bytes` has an EXIF or an XMP that was not read: `exif` and `xmp` say what was. `false` for
/// the formats whose blocks are taken as they are (JPEG, PNG, WebP: `Original::unread` looks at them).
pub(crate) fn in_file(bytes: &[u8], (exif, xmp): (bool, bool)) -> bool {
    if [b"II*\0", b"MM\0*", b"II+\0", b"MM\0+"].iter().any(|start| bytes.starts_with(*start)) {
        // A tag of another type is an error, not a missing one.
        return !xmp && Decoder::new(Cursor::new(bytes)).is_ok_and(|mut d| !matches!(d.find_tag(Tag::Unknown(700)), Ok(None)));
    }
    if bytes.get(4..8) == Some(b"ftyp") {
        let (has_exif, has_xmp) = items(bytes).unwrap_or_default();
        return !xmp && has_xmp || !exif && has_exif && lenient(|r| r.read_from_container(&mut Cursor::new(bytes))).is_none();
    }
    if bytes.starts_with(b"\0\0\0\x0CJXL ") {
        // One of 8 bytes at most is empty: the EXIF has 4 before it, and both their kind when compressed.
        let has = |kind: &[u8; 4]| boxes(bytes).any(|(k, data)| data.len() > 8 && (k == kind || k == b"brob" && data.starts_with(kind)));
        return !xmp && has(b"xml ") || !exif && has(b"Exif") && !jxl_exif_reads(bytes);
    }
    false
}

/// The boxes of `b` (ISO 14496-12), each with its kind and its content, which ends with the file at most.
fn boxes(mut b: &[u8]) -> impl Iterator<Item = (&[u8], &[u8])> {
    std::iter::from_fn(move || {
        let (kind, short) = (b.get(4..8)?, u64::from(u32_at(b, 0, false)?));
        let (head, len) = match short {
            0 => (8, b.len() as u64),
            1 => (16, u64::from_be_bytes(b.get(8..16)?.try_into().ok()?)),
            n => (8, n),
        };
        let end = usize::try_from(len).unwrap_or(usize::MAX).min(b.len());
        let content = b.get(head..end)?;
        b = &b[end..];
        Some((kind, content))
    })
}

/// The content of the first box of a `kind` in `b`.
fn inside<'a>(b: &'a [u8], kind: &[u8; 4]) -> Option<&'a [u8]> {
    boxes(b).find(|(k, _)| k == kind).map(|(_, data)| data)
}

/// Whether a HEIC or an AVIF has an EXIF, and an XMP of its picture: not that of another picture in it,
/// as a gain map has. `None` when its list of items cannot be read.
fn items(bytes: &[u8]) -> Option<(bool, bool)> {
    // The version, before the content of each of these.
    let meta = inside(bytes, b"meta")?.get(4..)?;
    let id = |b: &[u8], at: usize, wide: bool| if wide { u32_at(b, at, false) } else { u16_at(b, at, false).map(u32::from) };
    let primary = inside(meta, b"pitm").and_then(|p| id(p, 4, *p.first()? > 0));
    let list = inside(meta, b"iinf")?;
    let (mut exif, mut xmps) = (false, Vec::new());
    for (_, item) in boxes(list.get(if *list.first()? == 0 { 6 } else { 8 }..)?).filter(|(k, _)| k == b"infe") {
        // Version 2 has an id of 2 bytes, 3 one of 4; then a number of 2 and the kind.
        let Some(wide) = item.first().map(|v| *v > 2) else { continue };
        let at = if wide { 10 } else { 8 };
        match item.get(at..at + 4) {
            Some(b"Exif") => exif = true,
            Some(b"mime") if item.windows(19).any(|w| w == b"application/rdf+xml") => xmps.extend(id(item, 4, wide)),
            _ => {}
        }
    }
    let refs = inside(meta, b"iref").unwrap_or_default();
    let wide = refs.first().is_some_and(|v| *v > 0);
    let size = if wide { 4 } else { 2 };
    // The pictures an XMP is of.
    let of = |xmp: u32| -> Vec<u32> {
        let tied = boxes(refs.get(4..).unwrap_or_default()).filter(|(k, data)| k == b"cdsc" && id(data, 0, wide) == Some(xmp));
        tied.flat_map(|(_, data)| (size + 2..data.len()).step_by(size).filter_map(move |at| id(data, at, wide))).collect()
    };
    // A real file has one or two: each looks through all the ties.
    let xmp = xmps.into_iter().take(64).map(of).any(|of| of.is_empty() || primary.is_some_and(|p| of.contains(&p)));
    Some((exif, xmp))
}

#[cfg(test)]
mod tests {
    use image::DynamicImage;

    use crate::encode::{Format, Options, Original};
    use crate::meta_strip::Keep;

    /// A made-up XMP: a title and nothing else.
    const XMP: &str = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title><rdf:Alt><rdf:li xml:lang="x-default">Made up</rdf:li></rdf:Alt></dc:title></rdf:Description></rdf:RDF></x:xmpmeta>"#;

    /// A made-up EXIF: the maker "Testcam".
    fn exif() -> Vec<u8> {
        let field = exif::Field { tag: exif::Tag::Make, ifd_num: exif::In::PRIMARY, value: exif::Value::Ascii(vec![b"Testcam".to_vec()]) };
        crate::meta::write_exif(&[field], true).unwrap()
    }

    /// A PNG of 8 × 6 pixels with the blocks given as they are.
    fn png(exif: Option<&[u8]>, xmp: Option<&[u8]>) -> Vec<u8> {
        use image::ImageEncoder;
        let mut out = std::io::Cursor::new(Vec::new());
        let mut e = image::codecs::png::PngEncoder::new(&mut out);
        if let Some(exif) = exif {
            e.set_exif_metadata(exif.to_vec()).unwrap();
        }
        DynamicImage::new_rgb8(8, 6).write_with_encoder(e).unwrap();
        crate::meta_write::png_chunks(out.into_inner(), xmp, None)
    }

    fn original(bytes: &[u8], name: &str) -> Original {
        Original::with_meta_of(crate::decode::decode_full(bytes, name).unwrap(), bytes, name)
    }

    /// Whether a new file of `original` would be said to go without what cannot be read.
    fn said(original: &Original, format: Format, meta: Keep) -> bool {
        original.left_out(&Options { format, meta, ..Options::default() }).unread
    }

    /// The bytes `from` of `file` changed to `to`, as long, everywhere.
    fn changed(mut file: Vec<u8>, from: &[u8], to: &[u8]) -> Vec<u8> {
        let at: Vec<usize> = file.windows(from.len()).enumerate().filter(|(_, w)| *w == from).map(|(i, _)| i).collect();
        assert!(!at.is_empty() && from.len() == to.len());
        at.into_iter().for_each(|i| file[i..i + to.len()].copy_from_slice(to));
        file
    }

    /// METMUTI: blocks taken as they are, which cannot be read: a file that keeps them as they were says
    /// nothing, one that goes without says it (the place left out, a picture changed, a TIFF, which has
    /// the EXIF field by field). What is read is never said, nor anything when nothing is kept.
    #[test]
    fn a_block_not_read_is_said_when_it_goes() {
        let utf16: Vec<u8> = [0xFF, 0xFE].into_iter().chain(XMP.encode_utf16().flat_map(u16::to_le_bytes)).collect();
        let twice = XMP.replace(r#"rdf:about="""#, r#"rdf:about="" rdf:about="""#);
        for (what, xmp) in [("UTF-16", &utf16[..]), ("a byte short", &XMP.as_bytes()[..XMP.len() - 1]), ("an attribute twice", twice.as_bytes())] {
            // A PNG's text chunk is UTF-8: a TIFF, whose tag is bytes.
            let tiff = original(&png(None, None), "a.png").with_xmp(xmp).encode(&Options { format: Format::Tiff, ..Options::default() }).unwrap();
            let one = original(&tiff, "a.tif");
            assert!(!said(&one, Format::Tiff, Keep::All), "{what}: kept as it was");
            assert!(said(&one, Format::Tiff, Keep::NoPlace), "{what}: without the place");
            assert!(!said(&one, Format::Tiff, Keep::Nothing), "{what}: nothing kept");
            assert!(said(&one.changed(true), Format::Jpeg, Keep::All), "{what}: changed");
        }
        let one = original(&png(Some(b"made up, no EXIF at all"), None), "a.png");
        assert!(!said(&one, Format::Png, Keep::All) && said(&one, Format::Tiff, Keep::All) && said(&one, Format::Png, Keep::NoPlace));
        assert!(!said(&one, Format::Bmp, Keep::NoPlace), "a format that holds none");
        assert!(said(&one.changed(true), Format::Png, Keep::All));
        let good = original(&png(Some(&exif()), Some(XMP.as_bytes())), "a.png");
        for format in [Format::Jpeg, Format::Png, Format::Tiff, Format::Pdf] {
            assert!(!said(&good, format, Keep::All) && !said(&good, format, Keep::NoPlace), "{format:?}");
        }
        let good = good.changed(true);
        assert!(!said(&good, Format::Png, Keep::All) && !said(&good, Format::Png, Keep::NoPlace));
    }

    /// METMUTI: blocks the readers do not find though the file has them, lost whatever is kept: the XMP
    /// of a TIFF written as text, that of an AVIF tied to no picture, an EXIF there that is not one, the
    /// boxes of a JPEG XL. The same files whole say nothing.
    #[test]
    fn a_block_not_found_is_said() {
        let source = original(&png(Some(&exif()), Some(XMP.as_bytes())), "a.png");
        let made = |format| source.encode(&Options { format, ..Options::default() }).unwrap();
        // The entry of tag 700: type 1, the bytes, made 2, a text.
        let text = changed(made(Format::Tiff), &[0xBC, 2, 1, 0], &[0xBC, 2, 2, 0]);
        let boxed = |kind: &[u8; 4], data: &[u8]| [&((data.len() + 8) as u32).to_be_bytes()[..], kind, data].concat();
        let jxl = |exif: &[u8]| [&b"\0\0\0\x0CJXL \r\n\x87\n"[..], &boxed(b"ftyp", b"jxl \0\0\0\0jxl "), &boxed(b"Exif", &[&[0; 4], exif].concat()), &boxed(b"jxlc", &crate::decode::cut::tests::GRADIENT)].concat();
        let mut cases = vec![("a.tif", made(Format::Tiff), text), ("a.jxl", jxl(&exif()), jxl(b"made up, no EXIF at all"))];
        if cfg!(feature = "heif") {
            cases.push(("a.avif", made(Format::Avif), changed(made(Format::Avif), b"cdsc", b"none")));
            cases.push(("b.avif", made(Format::Avif), changed(made(Format::Avif), &exif()[..8], b"made up!")));
        }
        for (name, whole, broken) in cases {
            assert!(!said(&original(&whole, name), Format::Png, Keep::All), "{name}, whole");
            let broken = original(&broken, name);
            assert!(said(&broken, Format::Png, Keep::All) && said(&broken, Format::Jpeg, Keep::NoPlace), "{name}");
            assert!(!said(&broken, Format::Png, Keep::Nothing), "{name}, nothing kept");
        }
    }
}
