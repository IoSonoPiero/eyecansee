//! The formats the editor does not write back over the original, or only through another program
//! (doubt E30.d4 of the audit of the 0.80.0): a DNG and a PSD edited, saved in their copy's format and
//! in the others, and a HEIC, read and written.

use super::*;
use crate::batch::{Job, Size, convert_with};

/// `named` still in what `doc` made of `original` gives in each of `formats`, by Save as….
fn left_by_save_as(original: &Original, size: (u32, u32), named: &[(&str, &[u8])], formats: &[Format]) -> Vec<String> {
    let mut all = Vec::new();
    for (edit, doc) in edits(size.0, size.1) {
        let o = for_save_as(&doc, original, None, &options());
        for &format in formats {
            for keep in Keep::ALL {
                let out = o.encode(&Options { format, meta: keep, webp_lossless: true, ..Options::default() }).unwrap();
                all.extend(named.iter().filter(|(_, p)| holds(&out, p)).map(|(what, _)| format!("Save as {format:?}: {what}, after {edit}, metadata {keep:?}")));
                if keep == Keep::All && !places(&out).iter().any(|p| find(p, b"<rdf:li>Ann</rdf:li>").is_some()) {
                    all.push(format!("Save as {format:?}: the author is gone after {edit}"));
                }
            }
        }
    }
    all
}

/// `named` still in what Convert makes of `bytes` in each of `formats`, a part of the picture cut away.
fn left_by_a_cut(bytes: &[u8], name: &str, named: &[(&str, &[u8])], formats: &[Option<Format>]) -> Vec<String> {
    let mut all = Vec::new();
    for &format in formats {
        for keep in Keep::ALL {
            let job = Job { format, size: Size::Crop(20, 40), options: Options { format: format.unwrap_or(Format::Jpeg), meta: keep, ..Options::default() }, ..Default::default() };
            let out = convert_with(bytes, name, &job, &|_| None, None).unwrap().1;
            all.extend(named.iter().filter(|(_, p)| holds(&out, p)).map(|(what, _)| format!("Convert to {format:?}: {what}, metadata {keep:?}")));
        }
    }
    all
}

/// A little-endian TIFF put together a part at a time.
struct Parts(Vec<u8>);

impl Parts {
    /// Where `data` was put.
    fn put(&mut self, data: &[u8]) -> u32 {
        self.0.resize(self.0.len().next_multiple_of(2), 0);
        let at = self.0.len() as u32;
        self.0.extend(data);
        at
    }

    /// Where the directory of `entries` was put: tag, type and data of each.
    fn directory(&mut self, mut entries: Vec<(u16, u16, Vec<u8>)>) -> u32 {
        entries.sort_by_key(|e| e.0);
        let mut out = (entries.len() as u16).to_le_bytes().to_vec();
        for (tag, kind, mut data) in entries {
            let count = (data.len() / [0, 1, 1, 2, 4, 8, 1, 1, 2, 4, 8][usize::from(kind)]) as u32;
            if data.len() > 4 {
                data = self.put(&data).to_le_bytes().to_vec();
            }
            data.resize(4, 0);
            out.extend([&tag.to_le_bytes()[..], &kind.to_le_bytes(), &count.to_le_bytes(), &data].concat());
        }
        out.extend([0; 4]);
        self.put(&out)
    }
}

/// The places of a DNG that hold a picture beside the sensor's.
const IN_A_DNG: [&str; 10] = [
    "the preview of the main directory",
    "the preview of a directory below",
    "GImage:Data in the XMP",
    "a maker note that begins as Nikon's",
    "the camera's private data (DNGPrivateData)",
    "the original RAW file kept in it (OriginalRawFileData)",
    "Photoshop thumbnail 1036",
    "a plug-in's resource of the Photoshop block (4000)",
    "a private tag of the main directory",
    "the user's comment of the EXIF",
];

/// A made-up DNG of 64 × 48 whose sensor gives `motif()`, already in colour and not compressed, with
/// the pictures `p` in the places `IN_A_DNG` and an author in its XMP. No camera made it.
fn dng(p: &[Vec<u8>]) -> Vec<u8> {
    let short = |v: &[u16]| v.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>();
    let long = |v: &[u32]| v.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>();
    let mut t = Parts(b"II*\0\0\0\0\0".to_vec());
    let sensor: Vec<u8> = motif().to_rgb8().as_raw().iter().flat_map(|&v| (u16::from(v) * 257).to_le_bytes()).collect();
    let (sensor_at, sensor_len) = (t.put(&sensor), sensor.len() as u32);
    let raw = t.directory(vec![
        (0xFE, 4, long(&[0])),
        (0x100, 4, long(&[64])),
        (0x101, 4, long(&[48])),
        (0x102, 3, short(&[16; 3])),
        (0x103, 3, short(&[1])),
        // LinearRaw: three colours for each pixel.
        (0x106, 3, short(&[34892])),
        (0x111, 4, long(&[sensor_at])),
        (0x115, 3, short(&[3])),
        (0x116, 4, long(&[48])),
        (0x117, 4, long(&[sensor_len])),
    ]);
    let preview = |t: &mut Parts, p: &[u8]| {
        let at = t.put(p);
        let tags = [(0xFE, 4, long(&[1])), (0x100, 4, long(&[40])), (0x101, 4, long(&[30])), (0x102, 3, short(&[8; 3])), (0x103, 3, short(&[7])), (0x106, 3, short(&[6])), (0x111, 4, long(&[at])), (0x115, 3, short(&[3])), (0x116, 4, long(&[30])), (0x117, 4, long(&[p.len() as u32]))];
        tags.to_vec()
    };
    let below = preview(&mut t, &p[1]);
    let below = t.directory(below);
    let exif = t.directory(vec![
        (0x9000, 7, b"0232".to_vec()),
        (0x927C, 7, [b"Nikon\0\x02\0\0\0", &p[3][..]].concat()),
        (0x9286, 7, [&b"ASCII\0\0\0"[..], b64(&p[9]).as_bytes()].concat()),
    ]);
    let irb = [resource(1036, &[&[0; 28][..], &p[6]].concat()), resource(4000, &p[7]), irb_of_iim(&[0x1C, 2, 80, 0, 3, b'A', b'n', b'n'])].concat();
    let mut main = preview(&mut t, &p[0]);
    main.extend([
        (0x10F, 2, b"TestPhone\0".to_vec()),
        (0x110, 2, b"Made up\0".to_vec()),
        (0x112, 3, short(&[1])),
        (0x14A, 4, long(&[raw, below])),
        (700, 1, packet(&format!("GImage:Data=\"{}\"", b64(&p[2])), "").into_bytes()),
        (34377, 1, irb),
        (34665, 4, long(&[exif])),
        // DNGVersion, UniqueCameraModel, ColorMatrix1 (the identity), AsShotNeutral, CalibrationIlluminant1 (D65).
        (50706, 1, vec![1, 4, 0, 0]),
        (50708, 2, b"Made up\0".to_vec()),
        (50721, 10, long(&[1, 1, 0, 1, 0, 1, 0, 1, 1, 1, 0, 1, 0, 1, 0, 1, 1, 1])),
        (50728, 5, long(&[1, 1, 1, 1, 1, 1])),
        (50778, 3, short(&[21])),
        (50740, 1, p[4].clone()),
        (50828, 7, p[5].clone()),
        (65000, 7, p[8].clone()),
    ]);
    let main = t.directory(main);
    t.0[4..8].copy_from_slice(&main.to_le_bytes());
    t.0
}

/// A DNG edited: its copy is a JPEG; Save as… and Convert write it in the other formats.
#[test]
fn a_dng_keeps_no_picture() {
    let p = pictures(300, IN_A_DNG.len() as u32);
    let bytes = dng(&p);
    let named: Vec<(&str, &[u8])> = IN_A_DNG.iter().zip(&p).map(|(what, p)| (*what, &p[..])).collect();
    // The sensor's picture, not a preview: 40 × 30.
    let shown = crate::decode::decode_full(&bytes, "a.dng").unwrap();
    assert_eq!(shown.dimensions(), (64, 48));
    let mut all = left(&bytes, "a.dng", None, &named);
    let original = Original::with_meta_of(shown, &bytes, "a.dng");
    let formats = [Format::Jpeg, Format::Png, Format::Webp, Format::Avif, Format::Tiff];
    all.extend(left_by_save_as(&original, (64, 48), &named, &formats));
    all.extend(left_by_a_cut(&bytes, "a.dng", &named, &formats.map(Some)));
    none_left(all);
}

/// A PSD edited: its copy is a JPEG; cut by "Rotate and crop" or by Convert it is written again as a
/// PSD, by ImageMagick. With an IPTC and without: then ImageMagick could be asked for the block.
#[cfg(feature = "magick")]
#[test]
fn a_psd_keeps_no_picture() {
    let p = pictures(320, 7);
    let named: [(&str, &[u8]); 7] = [
        ("GImage:Data in the XMP", &p[0]),
        ("a picture in a maker note that can move", &p[1]),
        ("the thumbnail of the EXIF", &p[2]),
        ("Photoshop thumbnail 1033", &p[3]),
        ("Photoshop thumbnail 1036", &p[4]),
        ("a plug-in's resource (4000)", &p[5]),
        ("the preview of the IPTC (2:202)", &p[6]),
    ];
    let thumbnail = |id: u16, p: &[u8]| resource(id, &[&[0; 28][..], p].concat());
    let exif = exif_block(&[maker_note(b"Nikon\0\x02\0\0\0", &p[1])], Some(&p[2]), &[]);
    let xmp = packet(&format!("GImage:Data=\"{}\"", b64(&p[0])), "");
    let iptc = irb_of_iim(&[&[0x1C, 2, 80, 0, 3, b'A', b'n', b'n', 0x1C, 2, 202][..], &(p[6].len() as u16).to_be_bytes(), &p[6]].concat());
    let rest = [thumbnail(1033, &p[3]), thumbnail(1036, &p[4]), resource(4000, &p[5]), resource(1058, &exif), resource(1060, xmp.as_bytes())].concat();
    let plain = crate::psd::encode(&motif(), b"", false).unwrap();
    // The resources come after the header (26 bytes) and the colour data, each with its length.
    let length = |at: usize| u32::from_be_bytes(plain[at..at + 4].try_into().unwrap()) as usize;
    let at = 30 + length(26);
    let mut all = Vec::new();
    for (what, resources, named) in [("with an IPTC", [iptc, rest.clone()].concat(), &named[..]), ("without an IPTC", rest, &named[..6])] {
        let bytes = [&plain[..at], &(resources.len() as u32).to_be_bytes(), &resources, &plain[at + 4 + length(at)..]].concat();
        let mut found = left(&bytes, "a.psd", None, named);
        let shown = crate::decode::decode_full(&bytes, "a.psd").unwrap();
        let (cut, _) = crate::save_back::encoded_beside(&bytes, "a.psd", shown.crop_imm(0, 0, 30, 20), None, Default::default(), true).unwrap();
        assert!(cut.starts_with(b"8BPS") && signed(&cut), "{what}: a PSD with its author");
        found.extend(named.iter().filter(|(_, p)| holds(&cut, p)).map(|(n, _)| format!("a PSD cut and written again: {n}")));
        found.extend(left_by_save_as(&Original::with_meta_of(shown, &bytes, "a.psd"), (64, 48), named, &[Format::Jpeg, Format::Png, Format::Webp, Format::Tiff]));
        found.extend(left_by_a_cut(&bytes, "a.psd", named, &[None, Some(Format::Jpeg), Some(Format::Tiff)]));
        all.extend(found.into_iter().map(|l| format!("{what}: {l}")));
    }
    none_left(all);
}

/// A HEIC, written by Save as… and by Convert when it cuts the photo, and one edited, whose copy is a
/// JPEG: `cargo test --release heic_keeps_no_picture_live -- --ignored --nocapture`
#[cfg(feature = "heif")]
#[test]
#[ignore = "needs FFmpeg with libx265 or libkvazaar"]
fn heic_keeps_no_picture_live() {
    use crate::heic_write::State;
    crate::heic_write::start_probe(|| {});
    crate::test_wait::Wait::within(60).until("FFmpeg tried", || crate::heic_write::state() != State::Checking);
    assert_eq!(crate::heic_write::state(), State::Ready, "no FFmpeg that writes HEIC");
    let p = pictures(340, 4);
    let xmp = packet(&format!("GImage:Data=\"{}\"", b64(&p[0])), "");
    let exif = exif_block(&[maker_note(b"Nikon\0\x02\0\0\0", &p[1])], Some(&p[2]), &[]);
    let irb = [resource(4000, &p[3]), irb_of_iim(&[0x1C, 2, 80, 0, 3, b'A', b'n', b'n'])].concat();
    let jpeg = jpeg_with(&[exif_segment(&exif), xmp_segment(&xmp), segment(0xED, &[JPEG_PHOTOSHOP, &irb].concat())], &[]);
    let named: [(&str, &[u8]); 4] = [("GImage:Data in the XMP", &p[0]), ("a picture in a maker note that can move", &p[1]), ("the thumbnail of the EXIF", &p[2]), ("a plug-in's resource (4000)", &p[3])];
    assert!(named.iter().all(|(_, p)| holds(&jpeg, p)));
    let original = Original::with_meta_of(crate::decode::decode_full(&jpeg, "a.jpg").unwrap(), &jpeg, "a.jpg");
    let mut all = left_by_save_as(&original, (64, 48), &named, &[Format::Heic]);
    all.extend(left_by_a_cut(&jpeg, "a.jpg", &named, &[Some(Format::Heic)]));
    // Converted whole, a HEIC has the first two (`left` says if not): it is the one edited.
    let heic = original.encode(&Options { format: Format::Heic, ..Options::default() }).unwrap();
    all.extend(left(&heic, "a.heic", None, &named[..2]));
    all.extend(left_by_a_cut(&heic, "a.heic", &named[..2], &[Some(Format::Heic), Some(Format::Jpeg)]));
    none_left(all);
}
