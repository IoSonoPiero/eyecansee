//! No picture of the original in a file saved after an edit, where it could still carry one beside its own
//! pixels (29/12): in the XMP (also the extended one of a JPEG), in the EXIF (thumbnail, maker
//! note), in the Photoshop block, in other segments, after the picture. Each test makes a file
//! holding such pictures, saves it as the editor does (a cover box, a crop, a line drawn; with all
//! the metadata, without the place, with none) and lists the pictures still found in the copy.
//!
//! Everything here is made up by these tests: the pictures are patterns, not photos; the maker
//! notes, blocks and trailers hold nothing a camera or a phone wrote.

use base64::Engine;

use super::*;
use crate::binary::find;
use crate::meta_write::{JPEG_PHOTOSHOP, JPEG_XMP, JPEG_XMP_EXT, irb_of_iim, resource};

mod converted;
mod others;

const GIMAGE: &str = "http://ns.google.com/photos/1.0/image/";
const GDEPTH: &str = "http://ns.google.com/photos/1.0/depthmap/";
const RDF: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";

/// A made-up picture, told from the others by its number: noise and stripes, as a JPEG file.
fn picture(n: u32, w: u32, h: u32) -> Vec<u8> {
    let noise = |x: u32, y: u32| x.wrapping_mul(2_654_435_761).wrapping_add(y.wrapping_mul(40_503)).wrapping_add(n.wrapping_mul(97_711)).wrapping_mul(2_246_822_519) >> 16;
    file(&DynamicImage::ImageRgb8(RgbImage::from_fn(w, h, |x, y| Rgb([noise(x, y) as u8, (noise(x, y) >> 8) as u8, (x * 5 + y * 3 + n) as u8]))), Format::Jpeg, false)
}

/// Pictures of 40 × 30, numbered from `from`.
fn pictures(from: u32, count: u32) -> Vec<Vec<u8>> {
    (from..from + count).map(|n| picture(n, 40, 30)).collect()
}

fn b64(data: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(data)
}

/// 48 bytes from the middle of `data`: enough to tell a picture, whatever became of its ends.
fn middle(data: &[u8]) -> Vec<u8> {
    data[data.len() / 2 - 24..data.len() / 2 + 24].to_vec()
}

/// Whether `file` still holds `picture`: its bytes as they are, in base64 as an XMP carries them
/// or in hexadecimal as a raw profile of a PNG does; looked for in the file, in the XMP of a JPEG
/// with its extended part put back, and in the XMP and the Photoshop block read back from it
/// (compressed in a PNG).
fn holds(file: &[u8], picture: &[u8]) -> bool {
    let hex: String = middle(picture).iter().map(|b| format!("{b:02x}")).collect();
    let needles = [middle(picture), middle(b64(picture).as_bytes()), hex.into_bytes()];
    places(file).iter().any(|p| needles.iter().any(|n| find(p, n).is_some()))
}

/// Where `holds` looks in `file`.
fn places(file: &[u8]) -> Vec<Vec<u8>> {
    let mut d = image::ImageReader::new(Cursor::new(file)).with_guessed_format().ok().and_then(|r| r.into_decoder().ok());
    let read = crate::meta_write::read(file, d.as_mut().map(|d| d as &mut dyn image::ImageDecoder));
    [Some(file.to_vec()), crate::meta_write::jpeg_xmp_whole(file), read.irb, read.xmp].into_iter().flatten().collect()
}

/// The author of `packet` is in `file`: no edit takes it out.
fn signed(file: &[u8]) -> bool {
    [Some(file.to_vec()), crate::meta_write::jpeg_xmp_whole(file)].iter().flatten().any(|p| find(p, b"<rdf:li>Ann</rdf:li>").is_some())
}

fn segment(marker: u8, body: &[u8]) -> Vec<u8> {
    [&[0xFF, marker][..], &((body.len() + 2) as u16).to_be_bytes(), body].concat()
}

fn xmp_segment(packet: &str) -> Vec<u8> {
    segment(0xE1, &[JPEG_XMP, packet.as_bytes()].concat())
}

fn exif_segment(tiff: &[u8]) -> Vec<u8> {
    segment(0xE1, &[b"Exif\0\0", tiff].concat())
}

/// `motif()` as a JPEG with these segments after its start and `tail` after its end.
fn jpeg_with(segments: &[Vec<u8>], tail: &[u8]) -> Vec<u8> {
    let plain = file(&motif(), Format::Jpeg, false);
    [&plain[..2], &segments.concat()[..], &plain[2..], tail].concat()
}

/// `motif()` as a PNG with these chunks after its header.
fn png_with(chunks: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
    let mut png = file(&motif(), Format::Png, false);
    let mut extra = Vec::new();
    for (kind, data) in chunks {
        crate::meta_write::chunk(&mut extra, kind, data);
    }
    png.splice(33..33, extra);
    png
}

/// An XMP packet with an author, these attributes and these elements in its description.
fn packet(attributes: &str, elements: &str) -> String {
    format!(
        concat!(
            "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"{rdf}\"><rdf:Description rdf:about=\"\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" ",
            "xmlns:xmp=\"http://ns.adobe.com/xap/1.0/\" xmlns:xmpGImg=\"http://ns.adobe.com/xap/1.0/g/img/\" xmlns:xmpNote=\"http://ns.adobe.com/xmp/note/\" ",
            "xmlns:GImage=\"{gimage}\" xmlns:GDepth=\"{gdepth}\" {attributes}><dc:creator><rdf:Seq><rdf:li>Ann</rdf:li></rdf:Seq></dc:creator>{elements}</rdf:Description></rdf:RDF></x:xmpmeta>"
        ),
        rdf = RDF,
        gimage = GIMAGE,
        gdepth = GDEPTH,
        attributes = attributes,
        elements = elements
    )
}

/// An EXIF with a camera's name, the sizes and `more` fields; in its second directory the JPEG
/// `thumbnail`, or the `strips` of one that is not compressed.
fn exif_block(more: &[Field], thumbnail: Option<&[u8]>, strips: &[&[u8]]) -> Vec<u8> {
    let mut w = Writer::new();
    let fields = [field(Tag::Make, Value::Ascii(vec![b"TestPhone".to_vec()])), field(Tag::PixelXDimension, Value::Long(vec![64])), field(Tag::PixelYDimension, Value::Long(vec![48]))];
    fields.iter().chain(more).for_each(|f| w.push_field(f));
    if let Some(t) = thumbnail {
        w.set_jpeg(t, In::THUMBNAIL);
    }
    if !strips.is_empty() {
        w.set_strips(strips, In::THUMBNAIL);
    }
    let mut tiff = Cursor::new(Vec::new());
    w.write(&mut tiff, false).unwrap();
    tiff.into_inner()
}

/// A maker note beginning with `start` that holds `preview`. Nothing a camera wrote: only its
/// first bytes are a maker's, where the program tells by them a note it can move.
fn maker_note(start: &[u8], preview: &[u8]) -> Field {
    field(Tag::MakerNote, Value::Undefined([start, preview].concat(), 0))
}

/// The edits that change the pixels: a cover box, a crop, a line drawn.
fn edits(w: u32, h: u32) -> [(&'static str, Doc); 3] {
    let mut cover = Doc::new(w, h, None);
    cover.objects.push(cover_at(0.0, 0.0, w as f32 / 2.0, h as f32 / 2.0));
    let mut crop = Doc::new(w, h, None);
    crop.crop = Crop::centred(w as f32 * 0.625, h as f32 * 0.625);
    let mut drawing = Doc::new(w, h, None);
    drawing.objects.push(obj(Shape::Line(Pt::new(-10.0, 0.0), Pt::new(10.0, 0.0), None), Style { color: [255, 0, 0], width: 2.0, ..Style::default() }));
    [("a cover box", cover), ("a crop", crop), ("a line drawn", drawing)]
}

/// The file the editor saves from `bytes` (and the photo's `sidecar`) with `doc`: Save copy and
/// Overwrite write the same one (`edit_page::save::make`).
fn edited(bytes: &[u8], name: &str, sidecar: Option<&[u8]>, doc: &Doc, keep: Keep) -> Vec<u8> {
    let original = Original::with_meta_beside(crate::decode::decode_full(bytes, name).unwrap(), bytes, name, sidecar);
    save_keeping(doc, &original, bytes, name, &options(), keep).unwrap()
}

/// Which of `pictures` (what each is, and its bytes) the copies of `bytes` still hold after each
/// edit, whatever is kept of the metadata; and whether the author went from a copy that keeps
/// them. The file made for the test must hold them all (N46.6: without one, nothing was tried).
fn left(bytes: &[u8], name: &str, sidecar: Option<&[u8]>, pictures: &[(&str, &[u8])]) -> Vec<String> {
    let there: Vec<_> = pictures.iter().filter(|(_, p)| holds(bytes, p) || sidecar.is_some_and(|s| holds(s, p))).collect();
    assert!(!pictures.is_empty() && there.len() == pictures.len(), "{name}: in the file made for the test only {:?}", there.iter().map(|p| p.0).collect::<Vec<_>>());
    let (w, h) = crate::decode::decode_full(bytes, name).unwrap().dimensions();
    let author = signed(bytes) || sidecar.is_some_and(signed);
    let mut left = Vec::new();
    for (edit, doc) in edits(w, h) {
        for keep in Keep::ALL {
            let out = edited(bytes, name, sidecar, &doc, keep);
            left.extend(there.iter().filter(|(_, p)| holds(&out, p)).map(|(what, _)| format!("{name}: {what}, after {edit}, metadata {keep:?}")));
            if author && keep != Keep::Nothing && !signed(&out) {
                left.push(format!("{name}: the author is gone after {edit}, metadata {keep:?}"));
            }
        }
    }
    left
}

fn none_left(left: Vec<String>) {
    assert!(left.is_empty(), "{} still in the saved file:\n{}", left.len(), left.join("\n"));
}

/// GImage:Data and GDepth:Data in the extended XMP of a JPEG, as the phones that write them do:
/// the whole picture and its depth map in base64, in segments of their own.
#[test]
fn extended_xmp_keeps_no_picture() {
    let (whole, depth) = (picture(1, 400, 300), picture(2, 160, 120));
    let ext = format!(
        "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"{RDF}\"><rdf:Description rdf:about=\"\" xmlns:GImage=\"{GIMAGE}\" xmlns:GDepth=\"{GDEPTH}\" GImage:Data=\"{}\" GDepth:Data=\"{}\"/></rdf:RDF></x:xmpmeta>",
        b64(&whole),
        b64(&depth)
    );
    assert!(ext.len() > 2 * 60_000, "in more than two segments: {}", ext.len());
    let guid: String = md5::compute(&ext).0.iter().map(|b| format!("{b:02X}")).collect();
    let piece = |(k, piece): (usize, &[u8])| segment(0xE1, &[JPEG_XMP_EXT, guid.as_bytes(), &(ext.len() as u32).to_be_bytes(), &((k * 60_000) as u32).to_be_bytes(), piece].concat());
    let main = packet(&format!("GImage:Mime=\"image/jpeg\" GDepth:Mime=\"image/jpeg\" GDepth:Format=\"RangeInverse\" xmpNote:HasExtendedXMP=\"{guid}\""), "");
    let segments: Vec<_> = std::iter::once(xmp_segment(&main)).chain(ext.as_bytes().chunks(60_000).enumerate().map(piece)).collect();
    let bytes = jpeg_with(&segments, &[]);
    none_left(left(&bytes, "a.jpg", None, &[("GImage:Data in the extended XMP", &whole), ("GDepth:Data in the extended XMP", &depth)]));
}

/// The pictures an XMP packet can hold in itself: the thumbnails (taken out since 0.73.1), the
/// previews of the pages, the whole picture and the depth map of the phones; the same from the
/// photo's sidecar, whose XMP joins the copy's.
#[test]
fn xmp_keeps_no_picture() {
    let p = pictures(10, 8);
    let image = |tag: &str, list: &str, p: &[u8]| format!("<xmp:{tag}><rdf:{list}><rdf:li rdf:parseType=\"Resource\"><xmpGImg:image>{}</xmpGImg:image></rdf:li></rdf:{list}></xmp:{tag}>", b64(p));
    let elements = [image("Thumbnails", "Alt", &p[0]), image("PageInfo", "Seq", &p[1]), format!("<GDepth:Confidence>{}</GDepth:Confidence>", b64(&p[2]))].concat();
    let main = packet(&format!("GImage:Data=\"{}\" GDepth:Data=\"{}\"", b64(&p[3]), b64(&p[4])), &elements);
    assert!(main.len() < 60_000, "in one segment: {}", main.len());
    let named: [(&str, &[u8]); 5] = [("xmp:Thumbnails", &p[0]), ("xmpGImg:image of xmp:PageInfo", &p[1]), ("GDepth:Confidence", &p[2]), ("GImage:Data", &p[3]), ("GDepth:Data", &p[4])];
    let mut all = left(&jpeg_with(&[xmp_segment(&main)], &[]), "a.jpg", None, &named);
    let side = packet(&format!("GImage:Data=\"{}\"", b64(&p[5])), &image("Thumbnails", "Alt", &p[6]));
    all.extend(left(&jpeg_with(&[], &[]), "a.jpg", Some(side.as_bytes()), &[("GImage:Data of the sidecar", &p[5]), ("xmp:Thumbnails of the sidecar", &p[6])]));
    // A packet that is not well-formed XML, which a conversion writes as it was (`xmp::fit`), goes.
    let broken = packet("", &image("Thumbnails", "Alt", &p[7])).replace("</rdf:Description>", "</rdf:Descriptio>");
    all.extend(left(&jpeg_with(&[xmp_segment(&broken)], &[]), "a.jpg", None, &[("xmp:Thumbnails of an XMP that is not well-formed", &p[7])]).into_iter().filter(|l| !l.contains("author")));
    none_left(all);
}

/// Where the entry `tag` of the directory at `dir` is in the big-endian EXIF `t`.
fn entry(t: &[u8], dir: usize, tag: u16) -> usize {
    let count = u16::from_be_bytes([t[dir], t[dir + 1]]) as usize;
    (0..count).map(|k| dir + 2 + 12 * k).find(|&e| t[e..e + 2] == tag.to_be_bytes()).unwrap()
}

/// Where the first and the second directory of the big-endian EXIF `t` are.
fn directories(t: &[u8]) -> (usize, usize) {
    let at = |i: usize| u32::from_be_bytes(t[i..i + 4].try_into().unwrap()) as usize;
    let first = at(4);
    (first, at(first + 2 + 12 * u16::from_be_bytes([t[first], t[first + 1]]) as usize))
}

/// The thumbnail of the EXIF: a JPEG (taken out and zeroed since 0.73.1), one in two strips, one
/// whose length says more bytes than the block has, and those of an EXIF whose first or second
/// directory cannot be read (a count of entries past its end). In a JPEG and in a PNG.
#[test]
fn exif_keeps_no_thumbnail() {
    let p = pictures(20, 4);
    let raw: Vec<u8> = (0..576u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8).collect();
    let plain = exif_block(&[], Some(&p[0]), &[]);
    let strips = exif_block(&[], None, &[&raw[..288], &raw[288..]]);
    let mut long = exif_block(&[], Some(&p[1]), &[]);
    let length = entry(&long, directories(&long).1, 0x0202) + 8;
    let more = u32::from_be_bytes(long[length..length + 4].try_into().unwrap()) + 16;
    long[length..length + 4].copy_from_slice(&more.to_be_bytes());
    let (mut first, mut second) = (exif_block(&[], Some(&p[2]), &[]), exif_block(&[], Some(&p[3]), &[]));
    let at = directories(&first).0;
    first[at..at + 2].fill(0xFF);
    let at = directories(&second).1;
    second[at..at + 2].fill(0xFF);
    let cases: [(&str, &[u8], &[u8]); 5] = [
        ("the EXIF thumbnail", &plain, &p[0]),
        ("an EXIF thumbnail in two strips", &strips, &raw[..288]),
        ("an EXIF thumbnail said longer than the block", &long, &p[1]),
        ("the thumbnail of an EXIF whose first directory cannot be read", &first, &p[2]),
        ("the thumbnail of an EXIF whose second directory cannot be read", &second, &p[3]),
    ];
    let mut all = Vec::new();
    for (what, exif, thumbnail) in cases {
        all.extend(left(&jpeg_with(&[exif_segment(exif)], &[]), "a.jpg", None, &[(what, thumbnail)]));
        all.extend(left(&png_with(&[(b"eXIf", exif.to_vec())]), "a.png", None, &[(what, thumbnail)]));
    }
    none_left(all);
}

/// A preview inside the maker note, as some cameras keep one, and a picture in a tag that is not of
/// the EXIF standard: neither is in the EXIF of the copy.
#[test]
fn maker_note_keeps_no_picture() {
    let p = pictures(30, 2);
    let unknown = field(Tag(exif::Context::Exif, 0xEEEE), Value::Undefined(p[1].clone(), 0));
    let exif = exif_block(&[maker_note(b"MADE-UP MAKER NOTE\0", &p[0]), unknown], None, &[]);
    let named: [(&str, &[u8]); 2] = [("a picture in the maker note", &p[0]), ("a picture in an unknown tag of the EXIF", &p[1])];
    let mut all = left(&jpeg_with(&[exif_segment(&exif)], &[]), "a.jpg", None, &named);
    all.extend(left(&png_with(&[(b"eXIf", exif)]), "a.png", None, &named));
    none_left(all);
}

/// The Photoshop block: its thumbnails (1033, 1036: taken out since 0.73.1), a copy of the EXIF
/// with a thumbnail of its own (1058), a copy of the XMP with a picture (1060), the resource of a
/// plug-in (4000), the preview of the IPTC (2:202). In a JPEG; in a PNG and a TIFF, which keep the block too.
#[test]
fn photoshop_block_keeps_no_picture() {
    let p = pictures(40, 6);
    let thumbnail = |id: u16, p: &[u8]| resource(id, &[&[0; 28][..], p].concat());
    // The author of the copied XMP goes with the copy, that of the IPTC stays (made up, "Ann").
    let (exif, xmp) = (exif_block(&[], Some(&p[2]), &[]), packet(&format!("GImage:Data=\"{}\"", b64(&p[3])), "").replace("Ann", ""));
    let author = [0x1C, 2, 80, 0, 3, b'A', b'n', b'n'];
    let iptc = irb_of_iim(&[&author, &[0x1C, 2, 202][..], &(p[5].len() as u16).to_be_bytes(), &p[5]].concat());
    let irb = [thumbnail(1033, &p[0]), thumbnail(1036, &p[1]), resource(1058, &exif), resource(1060, xmp.as_bytes()), resource(4000, &p[4]), iptc].concat();
    let named: [(&str, &[u8]); 6] = [
        ("Photoshop thumbnail 1033", &p[0]),
        ("Photoshop thumbnail 1036", &p[1]),
        ("the thumbnail of the EXIF copied in the Photoshop block (1058)", &p[2]),
        ("a picture in the XMP copied in the Photoshop block (1060)", &p[3]),
        ("a picture in a plug-in's resource of the Photoshop block (4000)", &p[4]),
        ("the preview of the IPTC (2:202)", &p[5]),
    ];
    let mut files = vec![(jpeg_with(&[segment(0xED, &[JPEG_PHOTOSHOP, &irb].concat())], &[]), "a.jpg")];
    let from = crate::encode::tests::original_with(motif(), None, None, None, Some(irb));
    files.extend([(Format::Png, "a.png"), (Format::Tiff, "a.tif")].map(|(format, name)| (from.encode(&Options { format, ..Options::default() }).unwrap(), name)));
    let mut all = Vec::new();
    for (bytes, name) in &files {
        // The thumbnails are not in the two written by the program itself.
        all.extend(left(bytes, name, None, if *name == "a.jpg" { &named } else { &named[2..] }));
        for (edit, doc) in edits(64, 48) {
            let out = edited(bytes, name, None, &doc, Keep::All);
            assert!(places(&out).iter().any(|p| find(p, &author).is_some()), "{name}: the author of the IPTC, after {edit}");
        }
    }
    none_left(all);
}

/// Segments of a JPEG the program does not read, each holding a picture: a JFIF thumbnail,
/// FlashPix, JUMBF, one of a made-up kind.
fn other_segments(p: &[Vec<u8>]) -> Vec<Vec<u8>> {
    vec![
        segment(0xE0, &[&b"JFXX\0\x10"[..], &p[0]].concat()),
        segment(0xE2, &[&b"FPXR\0\0"[..], &p[1]].concat()),
        segment(0xEB, &[&b"JP\0\x01\0\0\0\x01"[..], &p[2]].concat()),
        segment(0xE5, &[&b"MADE-UP\0"[..], &p[3]].concat()),
    ]
}

const OTHER: [&str; 4] = ["a JFIF thumbnail (APP0 JFXX)", "a picture in a FlashPix segment (APP2 FPXR)", "a picture in a JUMBF segment (APP11)", "a picture in a segment of another kind (APP5)"];

/// The segments the program does not read and a picture after the end of the photo: none is
/// written again with a plain photo.
#[test]
fn other_segments_and_what_follows_are_not_copied() {
    let p = pictures(50, 5);
    let mut named: Vec<(&str, &[u8])> = OTHER.iter().zip(&p).map(|(what, p)| (*what, &p[..])).collect();
    named.push(("a picture after the end of the photo", &p[4]));
    none_left(left(&jpeg_with(&other_segments(&p), &p[4]), "a.jpg", None, &named));
}

/// The small trailer of a plain Samsung photo (`save_back::samsung_tail`), put back only after a
/// photo the editor did not change. It is told by its end and its size alone: a small
/// picture in it would go with it.
#[test]
fn small_trailer_keeps_no_picture() {
    let tiny = picture(60, 24, 18);
    assert!(tiny.len() < 4000, "{}", tiny.len());
    let bytes = jpeg_with(&[], &[&tiny[..], b"SEFT"].concat());
    assert!(crate::save_back::samsung_tail(&bytes).is_some(), "taken for Samsung's trailer");
    none_left(left(&bytes, "a.jpg", None, &[("a picture in a small trailer ending as Samsung's", &tiny)]));
}

/// An Ultra HDR photo with the pictures `p` in the segments `OTHER` and in its XMP, and with the
/// segment of ISO 21496-1 given too.
fn ultra_hdr_with(p: &[Vec<u8>]) -> (Vec<u8>, Vec<u8>) {
    let sample = crate::ultrahdr::tests::sample(64, 32);
    // The whole picture in its XMP too, as `xmp_keeps_no_picture` has it in a plain photo.
    let (_, s, e) = crate::jpeg_segments::segments(&sample).into_iter().find(|&(m, s, e)| m == 0xE1 && sample[s + 4..e].starts_with(JPEG_XMP)).unwrap();
    let xmp = String::from_utf8(sample[s + 4 + JPEG_XMP.len()..e].to_vec()).unwrap().replacen("<rdf:Description", &format!("<rdf:Description xmlns:GImage=\"{GIMAGE}\" GImage:Data=\"{}\"", b64(&p[4])), 1);
    let iso = segment(0xE2, b"urn:iso:std:iso:ts:21496:-1\0made up");
    let extra = [other_segments(p).concat(), iso.clone(), xmp_segment(&xmp)].concat();
    let mut bytes = [&sample[..2], &extra[..], &sample[2..s], &sample[e..]].concat();
    // The MPF says how long the photo is (little-endian, its table 26 bytes after its header).
    let length = find(&bytes, b"MPF\0").unwrap() + 4 + 26 + 4;
    let longer = u32::from_le_bytes(bytes[length..length + 4].try_into().unwrap()) + (extra.len() - (e - s)) as u32;
    bytes[length..length + 4].copy_from_slice(&longer.to_le_bytes());
    assert!(crate::ultrahdr::is(&bytes), "still Ultra HDR with the segments added");
    (bytes, iso)
}

/// An Ultra HDR photo keeps the segments of its original the encoder does not write
/// (`ultrahdr::keep_segments`), but once edited only those it needs to stay one, the MPF and the
/// data of ISO 21496-1. Saved as JPEG by Save as… too.
#[test]
fn ultra_hdr_copy_keeps_no_picture() {
    let p = pictures(70, 5);
    let (bytes, iso) = ultra_hdr_with(&p);
    let mut named: Vec<(&str, &[u8])> = OTHER.iter().zip(&p).map(|(what, p)| (*what, &p[..])).collect();
    named.push(("GImage:Data in the XMP", &p[4]));
    let mut all: Vec<_> = left(&bytes, "a.jpg", None, &named).into_iter().map(|l| format!("Ultra HDR, {l}")).collect();
    // With a sidecar that has one too.
    let mine = picture(75, 40, 30);
    let side = packet(&format!("GImage:Data=\"{}\"", b64(&mine)), "");
    all.extend(left(&bytes, "a.jpg", Some(side.as_bytes()), &[("GImage:Data of the sidecar", &mine)]).into_iter().map(|l| format!("Ultra HDR, {l}")));
    let original = Original::with_meta_of(crate::decode::decode_full(&bytes, "a.jpg").unwrap(), &bytes, "a.jpg");
    for (edit, doc) in edits(64, 32) {
        let o = for_save_as(&doc, &original, Some(std::sync::Arc::new(bytes.clone())), &options());
        for meta in [Keep::All, Keep::NoPlace] {
            let as_jpeg = o.hdr.as_ref().unwrap().write(&o.image, &Options { meta, ..Options::default() }).unwrap();
            all.extend(named.iter().filter(|(_, p)| holds(&as_jpeg, p)).map(|(what, _)| format!("Ultra HDR, Save as JPEG: {what}, after {edit}, metadata {meta:?}")));
            for out in [as_jpeg, edited(&bytes, "a.jpg", None, &doc, meta)] {
                assert!(crate::ultrahdr::is(&out) && find(&out, &iso).is_some(), "still Ultra HDR, after {edit}, metadata {meta:?}");
            }
        }
    }
    none_left(all);
}

/// A PNG: a picture in its XMP, and the raw profile of an EXIF with a thumbnail (exiftool's and
/// ImageMagick's way: not copied).
#[test]
fn png_keeps_no_picture() {
    let p = pictures(80, 2);
    let exif = exif_block(&[], Some(&p[1]), &[]);
    let hex: String = exif.iter().map(|b| format!("{b:02x}")).collect();
    let profile = format!("Raw profile type exif\0\nexif\n{:8}\n{hex}\n", exif.len());
    let png = png_with(&[(b"tEXt", profile.into_bytes())]);
    let png = crate::meta_write::png_chunks(png, Some(packet(&format!("GImage:Data=\"{}\"", b64(&p[0])), "").as_bytes()), None);
    let named: [(&str, &[u8]); 2] = [("GImage:Data in the XMP", &p[0]), ("the thumbnail of the EXIF in a raw profile", &p[1])];
    none_left(left(&png, "a.png", None, &named));
}

/// Audit N46.3: the colour chunks of a PNG longer than the standard says, and what follows the end
/// of a colour profile, can hold anything: they do not go into the copy. The profile itself stays.
#[test]
fn colour_data_keep_no_picture() {
    let p = pictures(140, 5);
    let mut all = Vec::new();
    for (kind, p) in [b"gAMA", b"cHRM", b"sRGB", b"cICP"].into_iter().zip(&p) {
        all.extend(left(&png_with(&[(kind, [&[0, 0, 0xB1, 0x8F][..], p].concat())]), "a.png", None, &[(std::str::from_utf8(kind).unwrap(), p)]));
    }
    let icc = include_bytes!("../../../../assets/icc/sRGB-v2-micro.icc");
    let bytes = jpeg_with(&[segment(0xE2, &[b"ICC_PROFILE\0\x01\x01", &icc[..], &p[4]].concat())], &[]);
    all.extend(left(&bytes, "a.jpg", None, &[("a picture after a colour profile", &p[4])]));
    for (edit, doc) in edits(64, 48) {
        for keep in Keep::ALL {
            assert_eq!(profile(&edited(&bytes, "a.jpg", None, &doc, keep)).as_deref(), Some(&icc[..]), "after {edit}, metadata {keep:?}");
        }
    }
    none_left(all);
}

/// Every format the editor writes back, each from a file of its own format made here with a
/// picture in its XMP, one in a maker note the program moves to a new EXIF (it begins as
/// Nikon's, which hold a preview) and one in the EXIF copied in the Photoshop block.
#[test]
fn every_format_keeps_no_picture() {
    let p = pictures(90, 3);
    let xmp = packet(&format!("GImage:Data=\"{}\"", b64(&p[0])), "");
    let exif = exif_block(&[maker_note(b"Nikon\0\x02\0\0\0", &p[1])], None, &[]);
    let irb = [resource(1058, &exif_block(&[], Some(&p[2]), &[])), irb_of_iim(&[0x1C, 2, 80, 0, 3, b'A', b'n', b'n'])].concat();
    let from = crate::encode::tests::original_with(motif(), Some(exif), None, Some(xmp.into_bytes()), Some(irb));
    let named: [(&str, &[u8]); 3] = [("GImage:Data in the XMP", &p[0]), ("a picture in a maker note that can move", &p[1]), ("the thumbnail of the EXIF copied in the Photoshop block (1058)", &p[2])];
    let mut all = Vec::new();
    for (format, name, webp_lossless) in [(Format::Jpeg, "a.jpg", false), (Format::Png, "a.png", false), (Format::Webp, "a.webp", true), (Format::Webp, "a.webp", false), (Format::Avif, "a.avif", false), (Format::Tiff, "a.tif", false)] {
        let bytes = from.encode(&Options { format, webp_lossless, ..Options::default() }).unwrap();
        // WebP and AVIF have no place for the Photoshop block.
        all.extend(left(&bytes, name, None, if matches!(format, Format::Webp | Format::Avif) { &named[..2] } else { &named }));
    }
    none_left(all);
}

/// "Save as…" from the editor (`for_save_as`): the result with the original's metadata, written by Save in another format in each format that keeps them.
#[test]
fn save_as_keeps_no_picture() {
    let p = pictures(100, 3);
    let xmp = packet(&format!("GImage:Data=\"{}\"", b64(&p[0])), "");
    let exif = exif_block(&[maker_note(b"MADE-UP MAKER NOTE\0", &p[1])], None, &[]);
    let irb = [resource(1058, &exif_block(&[], Some(&p[2]), &[])), irb_of_iim(&[0x1C, 2, 80, 0, 3, b'A', b'n', b'n'])].concat();
    let bytes = jpeg_with(&[exif_segment(&exif), xmp_segment(&xmp), segment(0xED, &[JPEG_PHOTOSHOP, &irb].concat())], &[]);
    let named: [(&str, &[u8]); 3] = [("GImage:Data in the XMP", &p[0]), ("a picture in the maker note", &p[1]), ("the thumbnail of the EXIF copied in the Photoshop block (1058)", &p[2])];
    assert!(named.iter().all(|(_, p)| holds(&bytes, p)));
    let original = Original::with_meta_of(crate::decode::decode_full(&bytes, "a.jpg").unwrap(), &bytes, "a.jpg");
    let formats = [("JPEG", Format::Jpeg, false), ("PNG", Format::Png, false), ("WebP", Format::Webp, false), ("AVIF", Format::Avif, false), ("TIFF", Format::Tiff, false), ("PDF with a quality", Format::Pdf, false), ("PDF without loss", Format::Pdf, true)];
    let mut all = Vec::new();
    for (edit, doc) in edits(64, 48) {
        let o = for_save_as(&doc, &original, None, &options());
        for (label, format, pdf_lossless) in formats {
            for keep in Keep::ALL {
                let out = o.encode(&Options { format, meta: keep, webp_lossless: true, pdf_lossless, ..Options::default() }).unwrap();
                all.extend(named.iter().filter(|(_, p)| holds(&out, p)).map(|(what, _)| format!("Save as {label}: {what}, after {edit}, metadata {keep:?}")));
            }
        }
    }
    none_left(all);
}

/// The page of a TIFF edited: its small copy beside it goes with the old page
/// (`tiff_file::rewrite::replace_page`), as `edit_page::pages::Page::make` writes the file.
#[test]
fn tiff_page_leaves_no_small_copy() {
    let bytes = crate::tiff_file::tests::one_with_thumbnail();
    let beside = |b: &[u8]| crate::tiff_file::pages(&mut Cursor::new(b)).unwrap().list.iter().map(|p| p.beside.len()).collect::<Vec<_>>();
    assert_eq!(beside(&bytes), [1], "the file made for the test");
    let page = crate::tiff_file::rewrite::alone(&bytes, 0);
    let original = Original::with_meta_of(crate::decode::decode_full(&page, "a.tif").unwrap(), &page, "a.tif");
    let (w, h) = original.image.dimensions();
    for (edit, doc) in edits(w, h) {
        let new = tiff_page(&doc, &original, &options(), Keep::All)(crate::encode::TiffCompression::Lzw).unwrap();
        let made = crate::tiff_file::rewrite::replace_page(&bytes, 0, &new).unwrap();
        assert_eq!(beside(&made), [0], "after {edit}");
    }
}

/// Places for a text of any kind, copied as they are: a comment of a JPEG and a text chunk of a
/// PNG (#218), the user's comment of the EXIF, a description and a property of a made-up
/// namespace in the XMP, the caption of the IPTC. A picture written there in base64 goes with the text.
#[test]
fn free_texts_keep_no_picture() {
    let p = pictures(120, 6);
    let comment = field(Tag::UserComment, Value::Undefined([&b"ASCII\0\0\0"[..], b64(&p[0]).as_bytes()].concat(), 0));
    let description = format!("<dc:description><rdf:Alt><rdf:li xml:lang=\"x-default\">{}</rdf:li></rdf:Alt></dc:description>", [&b64(&p[2])[..76], &b64(&p[2])[76..]].join("&#xA;"));
    let xmp = packet(&format!("xmlns:madeup=\"http://example.test/made-up/\" madeup:Preview=\"{}\"", b64(&p[1])), &description);
    let caption = b64(&p[5]);
    let irb = irb_of_iim(&[&[0x1C, 2, 120][..], &(caption.len() as u16).to_be_bytes(), caption.as_bytes()].concat());
    let jpeg = jpeg_with(&[exif_segment(&exif_block(&[comment], None, &[])), xmp_segment(&xmp), segment(0xED, &[JPEG_PHOTOSHOP, &irb].concat()), segment(0xFE, b64(&p[3]).as_bytes())], &[]);
    let png = png_with(&[(b"tEXt", [&b"Thumbnail\0"[..], b64(&p[4]).as_bytes()].concat())]);
    let named: [(&str, &[u8]); 5] = [("a picture in the user's comment of the EXIF", &p[0]), ("a picture in an XMP property of a made-up namespace", &p[1]), ("a picture in the description of the XMP", &p[2]), ("a picture in a comment of a JPEG", &p[3]), ("a picture in the caption of the IPTC", &p[5])];
    let mut all = left(&jpeg, "a.jpg", None, &named);
    all.extend(left(&png, "a.png", None, &[("a picture in a text chunk of a PNG", &p[4])]));
    none_left(all);
}

/// A TIFF of one picture is written anew: tags of its original that are not the metadata the
/// program reads (here Photoshop's layers, 37724, and a made-up private one) are not copied.
#[test]
fn tiff_tags_are_not_copied() {
    use tiff::encoder::{TiffEncoder, colortype};
    let p = pictures(130, 2);
    let mut out = Cursor::new(Vec::new());
    {
        let mut enc = TiffEncoder::new(&mut out).unwrap();
        let mut image = enc.new_image::<colortype::RGB8>(64, 48).unwrap();
        image.encoder().write_tag(tiff::tags::Tag::Unknown(37724), &p[0][..]).unwrap();
        image.encoder().write_tag(tiff::tags::Tag::Unknown(65000), &p[1][..]).unwrap();
        image.write_data(motif().to_rgb8().as_raw()).unwrap();
    }
    none_left(left(&out.into_inner(), "a.tif", None, &[("Photoshop's layers of a TIFF (37724)", &p[0]), ("a private tag of a TIFF", &p[1])]));
}

/// What a correction must leave as it is (`notes/regole/conversione.md`): a photo only turned,
/// written without encoding again, and a conversion change no pixel of the picture, and keep the
/// whole picture of the XMP and the maker note.
#[test]
fn a_turn_alone_and_a_conversion_keep_them() {
    let p = pictures(110, 2);
    let xmp = packet(&format!("GImage:Data=\"{}\"", b64(&p[0])), "");
    let exif = exif_block(&[maker_note(b"MADE-UP MAKER NOTE\0", &p[1])], None, &[]);
    let bytes = jpeg_with(&[exif_segment(&exif), xmp_segment(&xmp)], &[]);
    let turned = Doc { turn: Doc::new(48, 64, None).turn.then(Op::Cw), ..Doc::new(48, 64, None) };
    let out = edited(&bytes, "a.jpg", None, &turned, Keep::All);
    assert_eq!(crate::decode::decode_full(&out, "a.jpg").unwrap().dimensions(), (48, 64));
    assert!(holds(&out, &p[0]) && holds(&out, &p[1]) && signed(&out), "a turn alone");
    let original = Original::with_meta_of(crate::decode::decode_full(&bytes, "a.jpg").unwrap(), &bytes, "a.jpg");
    for format in [Format::Jpeg, Format::Png] {
        let copy = original.encode(&Options { format, ..Options::default() }).unwrap();
        assert!(holds(&copy, &p[0]) && holds(&copy, &p[1]) && signed(&copy), "converted to {format:?}");
    }
}

/// The colour profile of `file`.
fn profile(file: &[u8]) -> Option<Vec<u8>> {
    use image::ImageDecoder;
    let mut d = image::ImageReader::new(Cursor::new(file)).with_guessed_format().unwrap().into_decoder().unwrap();
    d.icc_profile().unwrap().or(crate::meta_write::read(file, None).icc)
}

/// What an edited copy still says of the photo: when it was taken, the times, the lens in the
/// fields of the standard, the title typed in Windows (not in a TIFF, which never had it), the
/// place unless it was left out, the colour profile; upright, as its pixels. With no metadata, only
/// the profile. The shot and its place, in the open sea, are made up.
#[test]
fn an_edited_copy_keeps_the_shot() {
    let ascii = |t: &str| Value::Ascii(vec![t.as_bytes().to_vec()]);
    let rational = |v: &[(u32, u32)]| Value::Rational(v.iter().map(|&(num, denom)| exif::Rational { num, denom }).collect());
    let title = field(Tag(exif::Context::Tiff, 0x9C9B), Value::Byte("Sea".encode_utf16().flat_map(u16::to_le_bytes).collect()));
    let shot = [
        field(Tag::DateTimeOriginal, ascii("2001:02:03 04:05:06")),
        field(Tag::ExposureTime, rational(&[(1, 125)])),
        field(Tag::FNumber, rational(&[(28, 10)])),
        field(Tag::PhotographicSensitivity, Value::Short(vec![200])),
        field(Tag::FocalLength, rational(&[(50, 1)])),
        field(Tag::LensModel, ascii("Made-up lens")),
    ];
    let place = [
        field(Tag::GPSLatitudeRef, ascii("N")),
        field(Tag::GPSLatitude, rational(&[(12, 1), (20, 1), (0, 1)])),
        field(Tag::GPSLongitudeRef, ascii("E")),
        field(Tag::GPSLongitude, rational(&[(67, 1), (52, 1), (0, 1)])),
    ];
    let fields: Vec<Field> = shot.iter().chain(&place).chain([&title, &field(Tag::Orientation, Value::Short(vec![6]))]).cloned().collect();
    let icc = include_bytes!("../../../../assets/icc/AdobeCompat-v2.icc");
    let xmp = packet("xmlns:photoshop=\"http://ns.adobe.com/photoshop/1.0/\" photoshop:City=\"Madeupville\"", "");
    let irb = irb_of_iim(&[&[0x1C, 2, 90, 0, 11][..], b"Madeupville"].concat());
    let blocks = [exif_segment(&exif_block(&fields, None, &[])), xmp_segment(&xmp), segment(0xE2, &[&b"ICC_PROFILE\0\x01\x01"[..], icc].concat()), segment(0xED, &[JPEG_PHOTOSHOP, &irb].concat())];
    let photo = jpeg_with(&blocks, &[]);
    let original = Original::with_meta_of(crate::decode::decode_full(&photo, "a.jpg").unwrap(), &photo, "a.jpg");
    for (format, name) in [(Format::Jpeg, "a.jpg"), (Format::Png, "a.png"), (Format::Webp, "a.webp"), (Format::Tiff, "a.tif")] {
        let from = if format == Format::Jpeg { photo.clone() } else { original.encode(&Options { format, webp_lossless: true, ..Options::default() }).unwrap() };
        for ((edit, doc), keep) in edits(48, 64).into_iter().flat_map(|e| Keep::ALL.map(|keep| (e.clone(), keep))) {
            let out = edited(&from, name, None, &doc, keep);
            let what = format!("{name}, after {edit}, metadata {keep:?}");
            let exif = exif::Reader::new().read_from_container(&mut Cursor::new(&out)).ok();
            let has = |f: &Field| exif.as_ref().and_then(|e| e.get_field(f.tag, In::PRIMARY)).is_some_and(|x| format!("{:?}", x.value) == format!("{:?}", f.value));
            for f in &shot {
                assert_eq!(has(f), keep != Keep::Nothing, "{what}: {}", f.tag);
            }
            assert_eq!(has(&title), keep != Keep::Nothing && format != Format::Tiff, "{what}: the title typed in Windows");
            for f in &place {
                assert_eq!(has(f), keep == Keep::All, "{what}: {}", f.tag);
            }
            assert_eq!(places(&out).iter().any(|p| find(p, b"Madeupville").is_some()), keep == Keep::All, "{what}: the city");
            let turned = exif.as_ref().and_then(|e| e.get_field(Tag::Orientation, In::PRIMARY)).and_then(|f| f.value.get_uint(0));
            assert!(turned.is_none_or(|o| o == 1), "{what}: orientation {turned:?}");
            assert_eq!(profile(&out).as_deref(), Some(&icc[..]), "{what}: the colour profile");
        }
    }
}

/// Convert without metadata leaves none of the original's, whatever blocks it had, also when it
/// cuts the photo to a size.
#[test]
fn converted_without_metadata_nothing_is_left() {
    let p = pictures(140, 9);
    let xmp = packet(&format!("GImage:Data=\"{}\"", b64(&p[0])), "");
    let exif = exif_block(&[maker_note(b"Nikon\0\x02\0\0\0", &p[1])], Some(&p[2]), &[]);
    let irb = [resource(4000, &p[3]), irb_of_iim(&[0x1C, 2, 80, 0, 3, b'A', b'n', b'n'])].concat();
    let blocks = [exif_segment(&exif), xmp_segment(&xmp), segment(0xED, &[JPEG_PHOTOSHOP, &irb].concat()), segment(0xFE, b64(&p[4]).as_bytes()), other_segments(&p[5..]).concat()];
    let photo = jpeg_with(&blocks, &p[0]);
    let mut all = Vec::new();
    for format in [Format::Jpeg, Format::Png, Format::Webp, Format::Avif, Format::Tiff, Format::Pdf] {
        for size in [crate::batch::Size::Same, crate::batch::Size::Crop(20, 40)] {
            let job = crate::batch::Job { format: Some(format), size, options: Options { format, meta: Keep::Nothing, ..Options::default() }, ..Default::default() };
            let out = crate::batch::convert_with(&photo, "a.jpg", &job, &|_| None, None).unwrap().1;
            all.extend(p.iter().enumerate().filter(|(_, p)| holds(&out, p)).map(|(n, _)| format!("{format:?}, {size:?}: the picture {n}")));
            assert!(!signed(&out), "{format:?}, {size:?}: the author");
        }
    }
    none_left(all);
}
