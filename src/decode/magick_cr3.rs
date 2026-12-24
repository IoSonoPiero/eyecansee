//! Tests of the Canon CR3 files kept from ImageMagick (`magick_door`): only rawler reads them,
//! whatever their name. The files here are ordinary beginnings of files (their `ftyp` box), and
//! the real photos of the private collection in the ignored test.

use super::*;

/// The first box of an ordinary file: `major`, then the `compatible` brands.
fn ftyp(major: &[u8; 4], compatible: &[&[u8; 4]]) -> Vec<u8> {
    let mut b = (16 + 4 * compatible.len() as u32).to_be_bytes().to_vec();
    b.extend(b"ftyp");
    b.extend(major);
    b.extend([0, 0, 0, 1]);
    compatible.iter().for_each(|c| b.extend(*c));
    b
}

/// The beginning of an ordinary CR3, with nothing after it: rawler cannot read it.
pub(crate) fn cr3_start() -> Vec<u8> {
    ftyp(b"crx ", &[b"crx ", b"isom"])
}

#[test]
fn cr3_told_by_its_content() {
    assert!(is_cr3(&cr3_start()));
    assert!(is_cr3(&ftyp(b"isom", &[b"crx "])), "among the compatible brands, as rawler");
    // The main brand counts whatever size the box says, and with the box not whole.
    for size in [0u32, 1, 8, u32::MAX] {
        assert!(is_cr3(&[&size.to_be_bytes()[..], &cr3_start()[4..]].concat()), "size {size}");
    }
    assert!(is_cr3(&cr3_start()[..12]));
    let others: [(&str, Vec<u8>); 13] = [
        ("HEIC", ftyp(b"heic", &[b"mif1", b"heic"])),
        ("HEIF", ftyp(b"mif1", &[b"heic", b"mif1"])),
        ("AVIF", ftyp(b"avif", &[b"avif", b"mif1", b"miaf"])),
        ("MP4", ftyp(b"isom", &[b"isom", b"iso2", b"mp41"])),
        ("MOV", ftyp(b"qt  ", &[b"qt  "])),
        ("JPEG XL", b"\0\0\0\x0CJXL \r\n\x87\n\0\0\0\x14ftypjxl \0\0\0\0jxl ".to_vec()),
        ("JPEG 2000", b"\0\0\0\x0CjP  \r\n\x87\n\0\0\0\x14ftypjp2 \0\0\0\0jp2 ".to_vec()),
        ("TIFF, DNG, NEF", b"II*\0\x08\0\0\0\0\0\0\0\0\0\0\0".to_vec()),
        ("JPEG", b"\xFF\xD8\xFF\xE0\0\x10JFIF\0\x01\x01\0".to_vec()),
        ("PNG", b"\x89PNG\r\n\x1A\n\0\0\0\x0DIHDR".to_vec()),
        ("the brand after the box", [ftyp(b"heic", &[b"mif1"]), b"crx ".to_vec()].concat()),
        ("cut short", cr3_start()[..11].to_vec()),
        ("empty", Vec::new()),
    ];
    for (what, bytes) in others {
        assert!(!is_cr3(&bytes), "{what} taken for a CR3");
    }
    assert!(is_cr3_name("a.CR3") && is_cr3_name("b.crm") && !is_cr3_name("a.cr2") && !is_cr3_name("cr3"));
}

/// Under every name, and with every format asked for, a CR3 never reaches ImageMagick; nor does a
/// compressed file. Any other file does, as before.
#[cfg(feature = "magick")]
#[test]
fn a_cr3_never_reaches_magick() {
    LET_IN.set(0);
    for bytes in [cr3_start(), ftyp(b"isom", &[b"crx "]), b"BZh91AY&SY".to_vec(), b"\x1F\x8B\x08\0\0\0\0\0\0\x03".to_vec()] {
        for format in [Some("cr3"), Some("dng"), Some("nef"), Some("arw"), Some("tiff"), Some("miff"), None] {
            assert!(magick(&bytes, format).is_err());
            assert!(magick_read(&bytes, format).is_err());
            assert!(magick_size(&bytes, format).is_err());
        }
        assert!(meta_ping(&bytes).is_none() && magick_meta(&bytes).exif.is_none());
        for name in ["x.cr3", "x.crm", "x.dng", "x.nef", "x.jpg", "x.tif", "x.heic", "x.miff", "x.psd", "x"] {
            assert!(decode(&bytes, name).is_err() && decode_full(&bytes, name).is_err() && thumbnail(&bytes, name, 64).is_err(), "{name}");
        }
    }
    assert_eq!(LET_IN.get(), 0, "given to ImageMagick");
    // The reverse: a PNG passes, and so does what other readers could not open.
    let mut png = Vec::new();
    DynamicImage::new_rgb8(4, 3).write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    assert_eq!(magick(&png, None).unwrap().width(), 4);
    assert!(LET_IN.get() > 0);
    for (name, bytes) in [("x.nef", &b"II*\0\x08\0\0\0\0\0\0\0\0\0\0\0"[..]), ("x.heic", &ftyp(b"heic", &[b"mif1"])), ("x.avif", &ftyp(b"avif", &[b"mif1"])), ("x.jpg", b"\xFF\xD8\xFF\xE0\0\x10JFIF\0")] {
        LET_IN.set(0);
        assert!(decode_full(bytes, name).is_err());
        assert!(LET_IN.get() > 0, "{name} no longer tried with ImageMagick");
    }
}

/// A CR3 that rawler cannot read, without ImageMagick: its reader's error, the same as with it,
/// never that the additional formats are missing, which would not open it. Converted too.
#[test]
fn a_cr3_not_opened_offers_nothing() {
    let bytes = cr3_start();
    let names = ["x.cr3", "x.crm", "x.dng", "x.jpg"];
    let job = crate::batch::Job { format: Some(crate::encode::Format::Png), ..Default::default() };
    let errors = |name| {
        let (id, converted) = crate::batch::convert(&bytes, name, &job).unwrap_err();
        assert_eq!(id, crate::fault::NOT_OPENED, "{name}");
        [decode(&bytes, name).unwrap_err(), decode_full(&bytes, name).unwrap_err(), thumbnail(&bytes, name, 64).unwrap_err(), converted]
    };
    let with = names.map(errors);
    let _missing = pretend_missing();
    assert_eq!(names.map(errors), with);
    assert!(with.iter().flatten().all(|e| !e.contains(MISSING)), "{with:?}");
    assert!(!crate::magick_addon::may_help("x.cr3", &with[0][0]) && !crate::magick_addon::may_help("x.CRM", "broken"));
    // A damaged file called .cr3 whose content says nothing: the same.
    let e = decode_full(b"nothing any reader knows, in a file of a few bytes", "x.cr3").unwrap_err();
    assert_ne!(e, MISSING);
}

/// Real CR3 photos, with their name and with others: rawler opens them and ImageMagick is never
/// asked, also when it is handed one directly, or one compressed.
/// `EYECANSEE_CR3=/a.cr3:/b.cr3 cargo test --release real_cr3 -- --ignored --nocapture`
#[test]
#[ignore = "CR3 photos of the private collection: EYECANSEE_CR3"]
fn real_cr3_live() {
    let files = std::env::var_os("EYECANSEE_CR3").expect("EYECANSEE_CR3 not set");
    for file in std::env::split_paths(&files) {
        let bytes = std::fs::read(&file).unwrap();
        assert!(is_cr3(&bytes));
        // What rawler makes of it by itself, as before the door.
        let own = raw(&bytes).unwrap();
        #[cfg(feature = "magick")]
        LET_IN.set(0);
        for name in ["x.cr3", "x.dng", "x.jpg", "x.nef", "x.tif", "x.heic"] {
            let full = decode_full(&bytes, name).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert!(full == own, "{name}: another picture");
            assert_eq!(thumbnail(&bytes, name, 256).unwrap_or_else(|e| panic!("{name}: {e}")), own.thumbnail(256, 256), "{name}");
            println!("{} as {name}: {}x{}", file.display(), full.width(), full.height());
        }
        #[cfg(feature = "magick")]
        {
            let dir = std::env::temp_dir().join("eyecansee-real-cr3");
            std::fs::create_dir_all(&dir).unwrap();
            let copy = dir.join("photo");
            let packed = |with: &str| {
                std::fs::write(&copy, &bytes).unwrap();
                let out = std::process::Command::new(with).arg("-c").arg(&copy).output().unwrap();
                assert!(out.status.success());
                out.stdout
            };
            for bytes in [bytes.clone(), packed("bzip2"), packed("gzip")] {
                for format in [Some("cr3"), Some("dng"), Some("nef"), None] {
                    assert!(magick(&bytes, format).is_err() && magick_read(&bytes, format).is_err() && magick_size(&bytes, format).is_err());
                }
                assert!(magick_meta(&bytes).exif.is_none());
                assert!(!["x.dng", "x.jpg"].iter().any(|n| !is_cr3(&bytes) && decode_full(&bytes, n).is_ok()));
            }
            std::fs::remove_dir_all(&dir).unwrap();
            assert_eq!(LET_IN.get(), 0, "given to ImageMagick");
        }
    }
}
