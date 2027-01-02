//! What comes after the end of the picture in a file (a Motion Photo video, MPF, a trailer) and
//! the plan of a save that keeps it.

use super::*;

/// The plan of `bytes` (`name`) with a cover box, or only turned, metadata kept as `keep`.
fn planned(bytes: &[u8], name: &str, cover: bool, keep: Keep) -> Plan {
    let original = Original::with_meta_of(crate::decode::decode_full(bytes, name).unwrap(), bytes, name);
    let (w, h) = original.image.dimensions();
    let mut doc = Doc::new(w, h, None);
    if cover {
        doc.objects.push(cover_at(0.0, 0.0, 8.0, 8.0));
    } else {
        doc.turned(Op::Cw);
    }
    plan_keeping(&doc, &original, bytes, name, "edited", &[], keep).unwrap()
}

/// A JPEG with an MPF segment listing pictures of the MP types `types` (the table only, no
/// picture after it: what the confirmation reads is the table).
fn with_mpf(types: &[u32]) -> Vec<u8> {
    let plain = file(&motif(), Format::Jpeg, false);
    let len = (types.len() * 16) as u32;
    let mut tiff = [&b"II*\0"[..], &8u32.to_le_bytes(), &1u16.to_le_bytes(), &0xB002u16.to_le_bytes(), &7u16.to_le_bytes(), &len.to_le_bytes(), &26u32.to_le_bytes(), &0u32.to_le_bytes()].concat();
    for t in types {
        tiff.extend([&t.to_le_bytes()[..], &[0; 12]].concat());
    }
    let body = [&b"MPF\0"[..], &tiff].concat();
    [&plain[..2], &[0xFF, 0xE2], &((body.len() + 2) as u16).to_be_bytes(), &body, &plain[2..]].concat()
}

/// Issue #201: the confirmation says what the file made leaves out besides the picture. A Motion
/// Photo's video when the photo is written again (the real ones only turned keep it:
/// `beyond_phone_samples`); pictures of their own in
/// the MPF (a depth map), not the previews; an item of Google's container other than the photo,
/// the gain map and the video; never the gain map of an Ultra HDR photo, which stays or is said
/// by `hdr_lost`.
#[test]
fn beyond_the_picture() {
    let none = Beyond::default();
    let plain = file(&motif(), Format::Jpeg, false);
    assert_eq!(planned(&plain, "a.jpg", true, Keep::All).beyond, none);
    assert_eq!(planned(&file(&motif(), Format::Png, false), "a.png", true, Keep::All).beyond, none);

    let thumb = file(&DynamicImage::ImageRgb8(RgbImage::from_pixel(16, 12, Rgb([9, 9, 9]))), Format::Jpeg, false);
    let motion = motion_photo(&motif(), &thumb);
    let video = Beyond { video: true, ..Beyond::default() };
    assert_eq!(planned(&motion, "a.jpg", true, Keep::All).beyond, video, "edited");
    // Its MPF segment (empty) keeps it from being turned whole: written again even only turned.
    assert_eq!(planned(&motion, "a.jpg", false, Keep::All).beyond, video, "only turned, not whole");

    let pictures = Beyond { pictures: true, ..Beyond::default() };
    assert_eq!(planned(&with_mpf(&[0x03_0000, 0x00_0000]), "a.jpg", true, Keep::All).beyond, pictures, "a depth map in the MPF");
    assert_eq!(planned(&with_mpf(&[0x03_0000, 0x02_0002]), "a.jpg", true, Keep::All).beyond, pictures, "a stereo shot");
    assert_eq!(planned(&with_mpf(&[0x03_0000, 0x01_0001, 0x01_0002]), "a.jpg", true, Keep::All).beyond, none, "previews only");

    let xmp = b"http://ns.adobe.com/xap/1.0/\0<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><Container:Item Item:Semantic=\"Primary\"/><Container:Item Item:Semantic=\"Depth\" Item:Length=\"6\"/></x:xmpmeta>";
    let depth = [&plain[..2], &[0xFF, 0xE1], &((xmp.len() + 2) as u16).to_be_bytes(), &xmp[..], &plain[2..], b"DEPTH!"].concat();
    assert_eq!(planned(&depth, "a.jpg", true, Keep::All).beyond, pictures, "a depth map in Google's container");
    assert_eq!(planned(&depth[..depth.len() - 6], "a.jpg", true, Keep::All).beyond, none, "named, but nothing after the photo");

    let hdr = crate::ultrahdr::tests::sample(64, 32);
    assert_eq!(planned(&hdr, "a.jpg", true, Keep::All).beyond, none, "Ultra HDR kept");
    let p = planned(&hdr, "a.jpg", true, Keep::Nothing);
    assert!(p.hdr_lost && p.beyond == none, "the gain map said as HDR lost, not as a picture");
}

/// Data after the end of a JPEG that is neither a video nor pictures the MPF lists (the trailer
/// of Samsung's portrait photos, with the second shot and the depth map): the confirmation says
/// they go, as for a video or a depth map (audit E.7). Zeros after the end are not data.
#[test]
fn beyond_unknown_data_after_the_end() {
    let plain = file(&motif(), Format::Jpeg, false);
    let tail = [&plain[..], &[0x5A; 100]].concat();
    assert_ne!(planned(&tail, "a.jpg", true, Keep::All).beyond, Beyond::default(), "100 bytes after the end lost without a line");
    let zeros = [&plain[..], &[0; 100]].concat();
    assert_eq!(planned(&zeros, "a.jpg", true, Keep::All).beyond, Beyond::default(), "zeros after the end");
}

/// A plain Samsung photo (its small trailer after the end: SEF, with the time and the country)
/// edited: the trailer goes, whatever is kept of the metadata, as what is in it is told only by its
/// end and its size, and the confirmation does not count it as other data; only turned, encoded
/// again (not whole blocks), the copy keeps it, as the viewer's Save does (DC3). A larger trailer (a
/// portrait's pictures) is still other data, and not put back (audit 6/12 E.1).
#[test]
fn samsung_trailer_goes_with_an_edit() {
    let tail = crate::save_back::tests::SAMSUNG_TAIL;
    let mut doc = Doc::new(64, 48, None);
    doc.objects.push(cover_at(0.0, 0.0, 8.0, 8.0));
    let saved = |doc: &Doc, bytes: &[u8], keep| {
        let original = Original::with_meta_of(crate::decode::decode_full(bytes, "a.jpg").unwrap(), bytes, "a.jpg");
        save_keeping(doc, &original, bytes, "a.jpg", &options(), keep).unwrap()
    };
    let photo = [file(&motif(), Format::Jpeg, false).as_slice(), tail].concat();
    for keep in Keep::ALL {
        assert_eq!(planned(&photo, "a.jpg", true, keep).beyond, Beyond::default(), "{keep:?}");
        let out = saved(&doc, &photo, keep);
        let end = crate::save_back::jpeg_end(&out).unwrap().0;
        assert_eq!(end, out.len(), "{keep:?}");
        assert_eq!(crate::decode::decode_full(&out, "a.jpg").unwrap().width(), 64, "{keep:?}");
    }
    let odd = [file(&DynamicImage::new_rgb8(70, 50), Format::Jpeg, false).as_slice(), tail].concat();
    let turned = Doc { turn: Doc::new(70, 50, None).turn.then(Op::Cw), ..Doc::new(50, 70, None) };
    assert!(saved(&turned, &odd, Keep::All).ends_with(tail), "only turned");
    let large = [file(&motif(), Format::Jpeg, false).as_slice(), &[7; 5000], tail].concat();
    assert!(planned(&large, "a.jpg", true, Keep::All).beyond.other, "a large trailer said");
    let out = saved(&doc, &large, Keep::All);
    assert_eq!(crate::save_back::jpeg_end(&out).unwrap().0, out.len(), "a large trailer not put back");
}

// `notes/test-files` is the developer's private collection: the tests that read it are left out on
// purpose (`#[ignore]`). The public zips of the `test-files` release hold other files.
/// The phone photos of the test files (as `phone_samples`): a video found where there is one,
/// not in the Pixel 8 photo marked as a Motion Photo without one; no picture of its own besides
/// gain maps; nothing lost when only turned with all the metadata, the video lost without.
#[test]
#[ignore = "phone photos of the private collection"]
fn beyond_phone_samples() {
    let dir = std::env::var_os("EYECANSEE_PHONE_SAMPLES").map_or_else(|| std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("notes/test-files/online/telefono"), std::path::PathBuf::from);
    let read = |name: &str| std::fs::read(dir.join(name)).unwrap_or_else(|e| panic!("{name} in {}: {e} (test-files/scarica.sh online-telefono)", dir.display()));
    // In those named by the phone the video is told by its first box.
    let told = |name: String| {
        let video = read(&name).windows(4).any(|w| w == b"ftyp");
        (name, video)
    };
    let named = phone_photos(&dir, &["MVIMG_", "PXL_"]).into_iter().map(told).collect::<Vec<_>>();
    assert!(named.iter().any(|(_, video)| *video) && named.iter().any(|(_, video)| !video), "one with a video and one without");
    let cases = [("motion_photo.jpeg", true), ("apple_gainmap_new.jpg", false), ("microvideo.jpeg", true)].map(|(n, video)| (n.to_string(), video));
    for (name, video) in cases.into_iter().chain(named) {
        let name = name.as_str();
        let bytes = read(name);
        let beyond = planned(&bytes, name, true, Keep::All).beyond;
        println!("{name}: {beyond:?}");
        assert_eq!(beyond, Beyond { video, ..Beyond::default() }, "{name}");
        // Only turned, with all the metadata: turned whole, the video with it.
        assert_eq!(planned(&bytes, name, false, Keep::All).beyond, Beyond::default(), "{name}: only turned");
        assert_eq!(planned(&bytes, name, false, Keep::Nothing).beyond.video, video, "{name}: turned without metadata, written again");
    }
}

/// JXLTRONCO, METMUTI: the copy of a JPEG XL without its end says so before it is made, and so does
/// that of a photo with metadata that cannot be read, when the copy goes without: not one only turned.
#[test]
fn not_whole_said_in_the_plan() {
    use crate::decode::cut::tests::{GRADIENT, opens_cut};
    let jxl = |bytes: &[u8]| planned(bytes, "a.jxl", true, Keep::All).meta_left_out;
    assert!(jxl(&GRADIENT[..opens_cut()]).cut && !jxl(&GRADIENT).cut);
    // An XMP that is not one.
    let png = crate::meta_write::png_chunks(file(&motif(), Format::Png, false), Some(b"<made up, not closed"), None);
    let unread = |cover, keep| planned(&png, "a.png", cover, keep).meta_left_out.unread;
    assert!(unread(true, Keep::All) && unread(false, Keep::NoPlace));
    assert!(!unread(false, Keep::All) && !unread(true, Keep::Nothing));
}

/// A copy written as JPEG says before it is made what of the original's metadata it has no room
/// for (#217); with no metadata kept, nothing.
#[test]
fn meta_too_large_said_in_the_plan() {
    let mut jpeg = Vec::new();
    motif().write_to(&mut Cursor::new(&mut jpeg), image::ImageFormat::Jpeg).unwrap();
    let original = Original::with_exif(motif(), Some(crate::encode::tests::caption_exif(70_000)));
    let mut doc = Doc::new(64, 48, None);
    doc.objects.push(cover_at(0.0, 0.0, 8.0, 8.0));
    let left = |keep| plan_keeping(&doc, &original, &jpeg, "x.jpg", "edited", &[], keep).unwrap().meta_left_out;
    assert_eq!(left(Keep::All).parts("and"), "EXIF");
    assert!(!left(Keep::Nothing).any());
    assert!(!plan_keeping(&doc, &Original::with_exif(motif(), None), &jpeg, "x.jpg", "edited", &[], Keep::All).unwrap().meta_left_out.any());
}
