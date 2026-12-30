//! The texts of a file outside EXIF, XMP and IPTC, kept in its copies (#218): the text chunks of
//! a PNG (title, author, description, copyright, comment, the parameters image generators
//! write…) with its colour chunks, the comments of a JPEG, the comment of a GIF. A PNG written
//! from a PNG gets its chunks as they were, a JPEG from a JPEG its comments; the other formats
//! get title, author, description, copyright and comment in their XMP (`xmp::fit_with`).

use std::io::Read;

use super::Format;

/// A text that has a place in XMP: dc:title, dc:creator, dc:description, dc:rights,
/// exif:UserComment.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Field {
    Title,
    Author,
    Description,
    Copyright,
    Comment,
}

/// What a file carries besides EXIF, XMP, IPTC and its colour profile.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Texts {
    /// The text chunks of a PNG (tEXt, zTXt, iTXt) as they were, but its XMP and the raw
    /// profiles of ImageMagick and exiftool (IPTC, EXIF: written from the other blocks, made to
    /// fit the copy): kind and data.
    pub png_text: Vec<([u8; 4], Vec<u8>)>,
    /// The colour chunks of a PNG (gAMA, cHRM, sRGB, cICP): kind and data.
    pub png_color: Vec<([u8; 4], Vec<u8>)>,
    /// The comments (COM segments) of a JPEG, as they were.
    pub jpeg_comments: Vec<Vec<u8>>,
    /// The same texts for the XMP of another format; authors in their order.
    pub fields: Vec<(Field, String)>,
}

/// The most a compressed PNG text is read to (a small file must not ask for much memory).
const INFLATED_MAX: u64 = 1 << 20;

/// The most all the compressed texts of a PNG are read to, together, and the most authors kept:
/// thousands of small chunks each expanding to a MB filled the memory (audit E.3). The chunks
/// past these are still copied into a PNG as they are.
const INFLATED_ALL: u64 = 4 << 20;
const AUTHORS: usize = 100;

impl Texts {
    pub fn is_empty(&self) -> bool {
        *self == Texts::default()
    }

    /// Those that can hold no picture (`holds_data`), for a picture the editor changed. A chunk of a
    /// PNG that cannot be read whole goes, since what it holds cannot be told.
    pub fn without_data(&self) -> Texts {
        let mut left = INFLATED_ALL;
        let mut readable = |kind: &[u8; 4], data: &[u8]| {
            let Some((_, value)) = png_text(kind, data, &mut left) else { return false };
            let whole = left > 0 && (kind == b"tEXt" || (value.len() as u64) < INFLATED_MAX);
            // A text in Latin-1 back to its bytes.
            let bytes = if kind == b"iTXt" { value.into_bytes() } else { value.chars().map(|c| c as u8).collect() };
            whole && !holds_data(&bytes)
        };
        Texts {
            png_text: self.png_text.iter().filter(|(kind, data)| readable(kind, data)).cloned().collect(),
            png_color: self.png_color.clone(),
            jpeg_comments: self.jpeg_comments.iter().filter(|c| !holds_data(c)).cloned().collect(),
            fields: self.fields.iter().filter(|(_, t)| !holds_data(t.as_bytes())).cloned().collect(),
        }
    }

    /// The fields for the XMP of a `format` file: none when it keeps them in their own place (a
    /// PNG's texts in a PNG, a JPEG's comments in a JPEG).
    pub fn for_xmp(&self, format: Format) -> &[(Field, String)] {
        let own = match format {
            Format::Png => !self.png_text.is_empty(),
            Format::Jpeg => !self.jpeg_comments.is_empty(),
            _ => false,
        };
        if own { &[] } else { &self.fields }
    }
}

/// Does the text `b` hold data and not words: more than 1000 ASCII characters in a row without a
/// space (base64, hexadecimal), or a picture as it is (JPEG, PNG, TIFF, WebP, GIF, HEIC). The ends of
/// the lines with the spaces that indent the next one, and the zeros of UTF-16, do not break the
/// row; the letters of other alphabets do, as some write without spaces.
pub fn holds_data(b: &[u8]) -> bool {
    let (mut row, mut indent) = (0, false);
    let long = b.iter().any(|&c| {
        row = match c {
            b' ' | b'\t' if indent => row,
            b' ' | b'\t' | 0x7F.. => 0,
            0x21..=0x7E => row + 1,
            _ => row,
        };
        indent = matches!(c, b'\r' | b'\n') || (indent && matches!(c, b' ' | b'\t' | 0));
        row > 1000
    });
    // Those whose mark is of letters only with a byte more that no text has: the length of a HEIC's
    // first box, the zero that ends a GIF's header.
    let webp = |b: &[u8]| b.starts_with(b"RIFF") && b.ends_with(b"WEBP");
    let gif = |b: &[u8]| b.starts_with(b"GIF8") && b.ends_with(&[0]);
    let heic = |b: &[u8]| b.starts_with(&[0, 0, 0]) && b.ends_with(b"ftyp");
    long || [&b"\xFF\xD8\xFF"[..], b"\x89PNG\r\n", b"II*\0", b"MM\0*"].iter().any(|s| crate::binary::find(b, s).is_some())
        || b.windows(12).any(webp)
        || b.windows(13).any(gif)
        || b.windows(8).any(heic)
}

/// The texts of a PNG, a JPEG or a GIF; none for the other files.
pub fn read(bytes: &[u8]) -> Texts {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        png(bytes)
    } else if bytes.starts_with(&[0xFF, 0xD8]) {
        let jpeg_comments: Vec<Vec<u8>> = crate::jpeg_segments::segments(bytes).into_iter().filter(|&(m, ..)| m == 0xFE).map(|(_, s, e)| bytes[s + 4..e].to_vec()).collect();
        let fields = jpeg_comments.iter().map(|c| text(c)).find(|c| !c.trim().is_empty()).map(|c| (Field::Comment, c)).into_iter().collect();
        Texts { jpeg_comments, fields, ..Texts::default() }
    } else if bytes.starts_with(b"GIF8") {
        let fields = gif_comment(bytes).map(|c| (Field::Comment, c)).into_iter().collect();
        Texts { fields, ..Texts::default() }
    } else {
        Texts::default()
    }
}

/// Every chunk of a PNG up to IEND: kind and data.
fn chunks(png: &[u8]) -> Vec<([u8; 4], &[u8])> {
    super::png_chunks::walk(png).map(|(_, kind, data)| ([kind[0], kind[1], kind[2], kind[3]], data)).take_while(|(kind, _)| kind != b"IEND").collect()
}

fn png(bytes: &[u8]) -> Texts {
    let mut t = Texts::default();
    let mut left = INFLATED_ALL;
    for (kind, data) in chunks(bytes) {
        match &kind {
            // Only as long as the standard says: a longer one can hold anything (audit N46.3).
            b"gAMA" | b"cICP" if data.len() == 4 => t.png_color.push((kind, data.to_vec())),
            b"cHRM" if data.len() == 32 => t.png_color.push((kind, data.to_vec())),
            b"sRGB" if data.len() == 1 => t.png_color.push((kind, data.to_vec())),
            b"tEXt" | b"zTXt" | b"iTXt" => {
                let Some((key, value)) = png_text(&kind, data, &mut left) else { continue };
                if key == "XML:com.adobe.xmp" || key.starts_with("Raw profile type") {
                    continue;
                }
                t.png_text.push((kind, data.to_vec()));
                let field = match key.to_ascii_lowercase().as_str() {
                    "title" => Field::Title,
                    "author" => Field::Author,
                    "description" => Field::Description,
                    "copyright" => Field::Copyright,
                    "comment" => Field::Comment,
                    _ => continue,
                };
                let authors = t.fields.iter().filter(|(f, _)| *f == Field::Author).count();
                if !value.trim().is_empty() && (if field == Field::Author { authors < AUTHORS } else { !t.fields.iter().any(|(f, _)| *f == field) }) {
                    t.fields.push((field, value));
                }
            }
            _ => {}
        }
    }
    t
}

/// Keyword and text of a PNG text chunk: tEXt and zTXt in Latin-1, iTXt in UTF-8, compressed or
/// not, expanded to `left` bytes at most (less what it took). `None` when it cannot be read.
fn png_text(kind: &[u8; 4], data: &[u8], left: &mut u64) -> Option<(String, String)> {
    let at = data.iter().position(|&c| c == 0)?;
    let key: String = data[..at].iter().map(|&c| c as char).collect();
    let rest = &data[at + 1..];
    let value = match kind {
        b"tEXt" => rest.iter().map(|&c| c as char).collect(),
        b"zTXt" => inflate(rest.get(1..)?, left)?.iter().map(|&c| c as char).collect(),
        _ => {
            // Compression flag and method, language and translated keyword, each ended by a zero.
            let (&flag, rest) = rest.split_first()?;
            let rest = rest.get(1..)?;
            let lang = rest.iter().position(|&c| c == 0)?;
            let rest = &rest[lang + 1..];
            let translated = rest.iter().position(|&c| c == 0)?;
            let raw = &rest[translated + 1..];
            String::from_utf8(if flag == 1 { inflate(raw, left)? } else { raw.to_vec() }).ok()?
        }
    };
    Some((key, value))
}

fn inflate(data: &[u8], left: &mut u64) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    flate2::read::ZlibDecoder::new(data).take(INFLATED_MAX.min(*left)).read_to_end(&mut out).ok()?;
    *left -= out.len() as u64;
    Some(out)
}

/// A comment's bytes as text: UTF-8 when they are, Latin-1 otherwise; without the zeros at its end.
fn text(b: &[u8]) -> String {
    let b = &b[..b.len() - b.iter().rev().take_while(|&&c| c == 0).count()];
    String::from_utf8(b.to_vec()).unwrap_or_else(|_| b.iter().map(|&c| c as char).collect())
}

/// The comments of a GIF (comment extensions), one per line; `None` without any.
fn gif_comment(b: &[u8]) -> Option<String> {
    // The sub-blocks from `i`: their data and where they end.
    let blocks = |mut i: usize| {
        let mut data = Vec::new();
        loop {
            let n = *b.get(i)? as usize;
            if n == 0 {
                return Some((data, i + 1));
            }
            data.extend_from_slice(b.get(i + 1..i + 1 + n)?);
            i += 1 + n;
        }
    };
    let table = |flags: u8| if flags & 0x80 != 0 { 3 << ((flags & 7) + 1) } else { 0 };
    let mut i = 13 + table(*b.get(10)?);
    let mut comments = Vec::new();
    loop {
        match *b.get(i)? {
            0x21 => {
                let (data, end) = blocks(i + 2)?;
                if b[i + 1] == 0xFE && !data.is_empty() {
                    comments.push(text(&data));
                }
                i = end;
            }
            0x2C => i = blocks(i + 10 + table(*b.get(i + 9)?) + 1)?.1,
            _ => break,
        }
    }
    (!comments.is_empty()).then(|| comments.join("\n"))
}

/// `png` with the text chunks `text` and the colour chunks `color` before its image data.
pub fn set_png(png: Vec<u8>, text: &[([u8; 4], Vec<u8>)], color: &[([u8; 4], Vec<u8>)]) -> Vec<u8> {
    if text.is_empty() && color.is_empty() {
        return png;
    }
    let Some(at) = super::png_chunks::up_to_pixels(&png).into_iter().find(|(_, kind, _)| *kind == b"IDAT").map(|(at, ..)| at) else { return png };
    let mut extra = Vec::new();
    // The colour first: the PNG specification wants it before the palette and the image data.
    for (kind, data) in color.iter().chain(text) {
        crate::meta_write::chunk(&mut extra, kind, data);
    }
    let mut out = png;
    out.splice(at..at, extra);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Words are told from data: long texts stay, in any alphabet; base64 does not, also in lines
    /// or in UTF-16, nor a picture as it is.
    #[test]
    fn data_told_from_words() {
        let row = "x".repeat(1001);
        let utf16: Vec<u8> = row.encode_utf16().flat_map(u16::to_le_bytes).collect();
        for data in [row.as_bytes(), &utf16, "abcdefgh\r\n".repeat(126).as_bytes(), "abcdefgh&#xA;".repeat(126).as_bytes(), b"a \xFF\xD8\xFF\xE0", b"\x89PNG\r\n\x1a\n"] {
            assert!(holds_data(data), "{:?}", &data[..data.len().min(20)]);
        }
        for words in ["x".repeat(1000), "a made-up caption ".repeat(500), "\u{5199}\u{771f}".repeat(2000), String::new()] {
            assert!(!holds_data(words.as_bytes()), "{:?}", words.chars().take(20).collect::<String>());
        }
    }

    /// Base64 in short lines, indented, is data too, words with spaces are not; and so is any of
    /// the pictures known by how it begins, but not its name in a text (audit S30.3). All made up.
    #[test]
    fn indented_data_and_other_pictures() {
        let line = "QUJD".repeat(19);
        for indent in ["    ", "\t"] {
            for end in ["\n", "\r\n"] {
                let text = format!("{indent}{line}{end}").repeat(30);
                assert!(holds_data(text.as_bytes()), "{text:?}");
                let utf16: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
                assert!(holds_data(&utf16), "{text:?} in UTF-16");
            }
        }
        for words in ["madeupwords ".repeat(250), "    a made-up line\n".repeat(200), "Saved as GIF89a, then RIFF and WEBP, then ftyp and II*".into()] {
            assert!(!holds_data(words.as_bytes()), "{words:?}");
        }
        for start in [&b"RIFF\x10\0\0\0WEBPVP8 "[..], b"GIF89a\x01\0\x01\0\0\0\0", b"II*\0\x08\0\0\0", b"MM\0*\0\0\0\x08", b"\0\0\0\x18ftypheic"] {
            assert!(holds_data(start) && holds_data(&[b"ASCII\0\0\0", start].concat()), "{start:?}");
        }
    }

    /// The XMP and the raw profiles (exiftool's EXIF, ImageMagick's IPTC) are not copied as
    /// texts: they are written from the blocks made to fit the copy.
    #[test]
    fn png_profiles_not_copied() {
        let mut png = crate::encode::tests::png_with_texts();
        let at = png.windows(4).position(|w| w == b"IDAT").unwrap() - 4;
        let mut extra = Vec::new();
        crate::meta_write::chunk(&mut extra, b"tEXt", b"Raw profile type exif\0\nexif\n4\n00000000\n");
        crate::meta_write::chunk(&mut extra, b"iTXt", b"XML:com.adobe.xmp\0\0\0\0\0<x:xmpmeta/>");
        png.splice(at..at, extra);
        let t = read(&png);
        assert_eq!(t.png_text.len(), 6);
        assert!(t.png_text.iter().all(|(_, d)| !d.starts_with(b"Raw profile") && !d.starts_with(b"XML:")));
        assert_eq!(t.png_color, [(*b"gAMA", 45455u32.to_be_bytes().to_vec())]);
        assert_eq!(t.fields.iter().map(|(f, _)| *f).collect::<Vec<_>>(), [Field::Title, Field::Description, Field::Author, Field::Copyright, Field::Comment]);
        assert_eq!(t.for_xmp(Format::Png), &[]);
        assert_eq!(t.for_xmp(Format::Jpeg).len(), 5);
    }

    /// A broken GIF or PNG gives what can be read, and nothing that is not there.
    #[test]
    fn broken_files() {
        assert!(read(b"GIF89a").is_empty());
        assert!(read(b"\x89PNG\r\n\x1a\n\0\0\0\x09tEXt").is_empty());
        assert_eq!(gif_comment(&[&b"GIF89a"[..], &[1, 0, 1, 0, 0, 0, 0], &[0x21, 0xFE, 2, b'h', b'i', 0, 0x3B]].concat()).as_deref(), Some("hi"));
        assert_eq!(gif_comment(&[&b"GIF89a"[..], &[1, 0, 1, 0, 0, 0, 0], &[0x21, 0xFE, 9, b'h']].concat()), None);
    }

    /// The comment of a JPEG with fill bytes before its segments is read, to be copied (Q31).
    #[test]
    fn jpeg_comment_after_fill_bytes() {
        let jpeg = [&[0xFF, 0xD8, 0xFF, 0xFE, 0, 8][..], b"a note", &[0xFF, 0xDA, 0, 2]].concat();
        let filled = crate::ultrahdr::tests::with_fill(&jpeg);
        for bytes in [&jpeg, &filled] {
            let t = read(bytes);
            assert_eq!(t.jpeg_comments, [b"a note"]);
            assert_eq!(t.fields, [(Field::Comment, "a note".to_string())]);
        }
    }

    /// A PNG of a few KB with many compressed authors, each a MB once expanded, and many short
    /// ones (audit E.3, scaled down: 5000 of them asked for 5 GB): what is kept of them stays
    /// small, the chunks are still copied as they are.
    #[test]
    fn many_compressed_texts_bounded() {
        let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::best());
        std::io::Write::write_all(&mut z, &vec![b'a'; INFLATED_MAX as usize]).unwrap();
        let packed = z.finish().unwrap();
        let mut png = Vec::new();
        image::DynamicImage::ImageRgb8(image::RgbImage::new(1, 1)).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let mut extra = Vec::new();
        for _ in 0..32 {
            crate::meta_write::chunk(&mut extra, b"zTXt", &[&b"Author\0\0"[..], &packed].concat());
        }
        for i in 0..1000 {
            crate::meta_write::chunk(&mut extra, b"tEXt", format!("Author\0someone {i}").as_bytes());
        }
        let at = png.windows(4).position(|w| w == b"IDAT").unwrap() - 4;
        png.splice(at..at, extra);
        let (t, most) = crate::test_alloc::peak(|| read(&png));
        let kept: usize = t.fields.iter().map(|(_, v)| v.len()).sum();
        assert!(kept <= 5 << 20 && most < 16 << 20, "{} MB of text kept, {} MB held, from a file of {} KB", kept >> 20, most >> 20, png.len() >> 10);
        assert!(t.fields.len() <= 100, "{} authors", t.fields.len());
        assert_eq!(t.png_text.len(), 1032, "every chunk copied");
    }

    /// Without the metadata, the texts and the comments go, the gamma stays (it is needed to
    /// show the picture right, as the colour profile); with a colour profile no colour chunk is
    /// written, the profile says it all.
    #[test]
    fn kept_as_chosen() {
        use crate::encode::{Options, Original};
        use crate::meta_strip::Keep;
        let png = crate::encode::tests::png_with_texts();
        let img = crate::decode::decode_full(&png, "x.png").unwrap();
        let original = Original::with_meta(img.clone(), &png);
        assert!(original.has_meta());
        let kinds = |o: &Options, original: &Original| crate::encode::tests::png_all_chunks(&original.encode(o).unwrap()).into_iter().map(|(k, _)| k).collect::<Vec<_>>();
        let none = kinds(&Options { format: Format::Png, meta: Keep::Nothing, ..Default::default() }, &original);
        assert!(none.contains(b"gAMA") && !none.iter().any(|k| matches!(k, b"tEXt" | b"zTXt" | b"iTXt")), "{none:?}");
        let no_place = kinds(&Options { format: Format::Png, meta: Keep::NoPlace, ..Default::default() }, &original);
        assert_eq!(no_place.iter().filter(|k| matches!(*k, b"tEXt" | b"zTXt" | b"iTXt")).count(), 6);
        // A real RGB profile: one that does not fit the pixels is left out (#214), and the gamma
        // would stay.
        let rgb = include_bytes!("../../assets/icc/sRGB-v2-micro.icc").to_vec();
        let with_icc = Original { icc: Some(rgb), ..Original::with_meta(img, &png) };
        assert!(!kinds(&Options { format: Format::Png, ..Default::default() }, &with_icc).contains(b"gAMA"));
    }

    /// The chunks read for the texts: every one up to IEND, those after the pixels too, from the
    /// eighth byte whatever the first eight are; a chunk longer than the file ends the list.
    #[test]
    fn chunks_up_to_iend() {
        let chunk = |kind: &[u8; 4], data: &[u8]| {
            let mut c = Vec::new();
            crate::meta_write::chunk(&mut c, kind, data);
            c
        };
        let sig = b"\x89PNG\r\n\x1a\n".as_slice();
        let kinds = |b: &[u8]| chunks(b).into_iter().map(|(kind, data)| (kind, data.to_vec())).collect::<Vec<_>>();
        let png = [sig, &chunk(b"IHDR", &[0; 13]), &chunk(b"IDAT", b"xy"), &chunk(b"tEXt", b"c\0d"), &chunk(b"IEND", b""), &chunk(b"tEXt", b"e\0f")].concat();
        assert_eq!(kinds(&png), [(*b"IHDR", vec![0; 13]), (*b"IDAT", b"xy".to_vec()), (*b"tEXt", b"c\0d".to_vec())]);
        let other = [b"8 bytes!".as_slice(), &png[8..]].concat();
        assert_eq!(kinds(&other), kinds(&png));
        let long = [sig, &chunk(b"tEXt", b"a\0b"), &[0xFF, 0xFF, 0xFF, 0xFF], b"tEXt", b"short", &chunk(b"tEXt", b"c\0d")].concat();
        assert_eq!(kinds(&long), [(*b"tEXt", b"a\0b".to_vec())]);
        assert_eq!(kinds(&png[..8 + 25 + 9]), [(*b"IHDR", vec![0; 13])], "IDAT cut in its data");
        assert_eq!(kinds(&png[..7]), []);
    }
}
