//! Tests of the door to ImageMagick (`magick_init`, #389): with ImageMagick missing, as on Windows
//! before the additional formats are downloaded, every place that calls it gives `MISSING` (or,
//! for the metadata, nothing) and calls none of it; a picture too large stays too large; and once
//! it is there again (the download arrived) everything reads as before. ImageMagick is taken as
//! missing on the test's own thread only (`pretend_missing`).

use super::*;

/// A MIFF, a format only ImageMagick reads, with the EXIF field Make: made by ImageMagick while
/// it is there.
#[cfg(feature = "magick")]
fn miff() -> Vec<u8> {
    use image::ImageEncoder;
    let field = exif::Field { tag: exif::Tag::Make, ifd_num: exif::In::PRIMARY, value: exif::Value::Ascii(vec![b"Maker".to_vec()]) };
    let mut jpeg = Vec::new();
    let mut e = image::codecs::jpeg::JpegEncoder::new(&mut jpeg);
    e.set_exif_metadata(crate::meta::write_exif(&[field], true).unwrap()).unwrap();
    e.write_image(&[200; 8 * 6 * 3], 8, 6, image::ExtendedColorType::Rgb8).unwrap();
    magick_init().unwrap();
    let wand = magick_rust::MagickWand::new();
    wand.read_image_blob(&jpeg).unwrap();
    wand.write_image_blob("miff").unwrap()
}

/// A format only ImageMagick reads: the viewer, the thumbnail and Save as / Convert say it is
/// missing, never an empty picture; once it is there the same file opens.
#[cfg(feature = "magick")]
#[test]
fn magick_only_format_says_missing() {
    let miff = miff();
    {
        let _missing = pretend_missing();
        assert_eq!(decode(&miff, "a.miff").unwrap_err(), MISSING);
        assert_eq!(thumbnail(&miff, "a.miff", 64).unwrap_err(), MISSING);
        assert_eq!(decode_full(&miff, "a.miff").unwrap_err(), MISSING);
        assert_eq!(magick(&miff, Some("miff")).unwrap_err().to_string(), MISSING);
        assert_eq!(magick_read(&miff, Some("miff")).err().unwrap().to_string(), MISSING);
        assert_eq!(magick_size(&miff, Some("miff")).unwrap_err().to_string(), MISSING);
    }
    // Not remembered as missing: the download may arrive while the program runs.
    assert_eq!(decode_full(&miff, "a.miff").unwrap().width(), 8);
}

/// The metadata of such a file (Save as, Convert): none without ImageMagick, and it is not asked.
#[cfg(feature = "magick")]
#[test]
fn magick_metadata_none_when_missing() {
    let miff = miff();
    {
        let _missing = pretend_missing();
        let m = magick_meta(&miff);
        assert!(m.exif.is_none() && m.xmp.is_none() && m.irb.is_none() && m.icc.is_none());
    }
    assert!(magick_meta(&miff).exif.is_some(), "the EXIF, with ImageMagick there");
}

/// The fallbacks. A RAW rawler does not know: without ImageMagick the user is told it is missing
/// (and offered it). A file with a reader of its own that cannot open it keeps that reader's
/// error, with ImageMagick or without (Piero, 6/12/2026: the true error, the download offered
/// under it by the viewer); with ImageMagick there, nothing is the offer either.
#[test]
fn fallbacks_say_missing() {
    let bytes = b"\xFF\xD8\xFF\xE0 not a picture at all, nothing for any reader".to_vec();
    for name in ["broken.nef", "broken.jpg", "broken.png"] {
        let with = decode_full(&bytes, name).unwrap_err();
        assert_ne!(with, MISSING, "{name}: the first reader's error with ImageMagick there");
        let _missing = pretend_missing();
        // Only for the RAW, and only with ImageMagick in the build to offer.
        let said = cfg!(feature = "magick") && name.ends_with(".nef");
        for (what, e) in [("full", decode_full(&bytes, name).unwrap_err()), ("viewer", decode(&bytes, name).unwrap_err()), ("thumbnail", thumbnail(&bytes, name, 64).unwrap_err())] {
            assert_eq!(e == MISSING, said, "{name} {what}: {e}");
        }
        if !said {
            assert_eq!(decode_full(&bytes, name).unwrap_err(), with, "{name}: the reader's own error");
        }
    }
}

/// A RAW photo rawler does not know offers the additional formats whatever it starts with, a TIFF
/// or a header of its own, and under the name of another format too (#440).
#[cfg(feature = "magick")]
#[test]
fn unknown_raw_says_missing() {
    let tiff = b"II*\0\x08\0\0\0\0\0\0\0\0\0 a camera nobody knows";
    let raws: [(&str, &[u8]); 8] = [
        ("a.nef", tiff),
        ("a.dng", tiff),
        ("a.iiq", b"MM\0*\0\0\0\x08\0\0\0\0\0\0 a camera nobody knows"),
        ("a.raf", b"FUJIFILMCCD-RAW 0201 a camera nobody knows"),
        ("a.mrw", b"\0MRM\0\0\0\x1C\0TTW\0\0\0\x14MM\0*\0\0\0\x08\0\0 a camera nobody knows"),
        ("a.rw2", b"IIU\0\x08\0\0\0\0\0\0\0\0\0 a camera nobody knows"),
        ("a.raw", b"a header nobody knows, of a camera nobody knows"),
        ("a.jpg", b"II*\0\x10\0\0\0CR\x02\0\0\0\0\0\0\0\0\0\0\0\0\0 a CR2 nobody knows"),
    ];
    for (name, bytes) in raws {
        assert_ne!(decode_full(bytes, name).unwrap_err(), MISSING, "{name}: with ImageMagick there");
        let _missing = pretend_missing();
        for (what, e) in [("full", decode_full(bytes, name).unwrap_err()), ("viewer", decode(bytes, name).unwrap_err()), ("thumbnail", thumbnail(bytes, name, 64).unwrap_err())] {
            // The thumbnail does not look into a file for its right name.
            assert!(e == MISSING || (what == "thumbnail" && name == "a.jpg"), "{name} {what}: {e}");
        }
    }
}

/// A picture too large is said so, not handed to the fallback, with ImageMagick missing too.
#[test]
fn too_large_not_missing() {
    let _missing = pretend_missing();
    let e = decode_full(&super::tests::audit_png(60000, 60000), "a.png").unwrap_err();
    assert!(crate::pixel_limit::is_too_large(&e), "{e}");
}

/// A RAW photo refused for what it declares (`raw_counts`), here a field of 32 GB in 26 bytes, is
/// said damaged and not tried with ImageMagick, there or missing (D532); one rawler does not know
/// still is.
#[cfg(feature = "magick")]
#[test]
fn refused_raw_is_damaged() {
    let bytes = [&b"II*\0\x08\0\0\0"[..], &crate::raw_size::tests::directory(&[(0x9999, 5, u32::MAX, 0)], 0)].concat();
    let refused = || {
        magick::LET_IN.set(0);
        for name in ["a.nef", "a.dng", "a.orf"] {
            for e in [decode_full(&bytes, name).unwrap_err(), decode(&bytes, name).unwrap_err(), thumbnail(&bytes, name, 64).unwrap_err()] {
                assert_eq!(crate::i18n::I18n::new("en").load_error(&e), "the file is damaged or cannot be read", "{name}: {e:?}");
                assert!(!crate::magick_addon::may_help(name, &e), "{name}: {e:?}");
            }
            assert!(decode_full_with(&bytes, name, &|_| None).err().unwrap().damaged, "{name}");
        }
        assert_eq!(magick::LET_IN.get(), 0, "given to ImageMagick");
    };
    refused();
    {
        let _missing = pretend_missing();
        refused();
    }
    assert!(decode_full(b"II*\0\x08\0\0\0\0\0\0\0\0\0 a camera nobody knows", "a.nef").is_err());
    assert!(magick::LET_IN.get() > 0, "a RAW rawler does not know no longer tried with ImageMagick");
}

/// A PSD saved over itself: without ImageMagick writing it says it is missing; turning one its
/// own reader cannot open says that reader's error.
#[cfg(feature = "magick")]
#[test]
fn psd_save_needs_it_turning_keeps_the_reader_error() {
    let img = DynamicImage::ImageRgb8(image::RgbImage::from_fn(30, 20, |x, _| image::Rgb([(x * 8) as u8, 100, 200])));
    let psd = crate::psd::encode(&img, b"", false).unwrap();
    let _missing = pretend_missing();
    assert_eq!(crate::psd::encode(&img, &psd, false).unwrap_err(), MISSING);
    assert_eq!(crate::save_back::encoded_back(&psd, "a.psd", img.clone()).unwrap_err(), MISSING);
    // This PSD (layers compressed by ImageMagick) its own reader cannot open: turned, it says
    // that reader's error, as any picture with a reader of its own (`magick_after`).
    let turn = crate::transform::Turn::default().then(crate::transform::Op::Cw);
    assert_ne!(crate::save_back::turned_file(&psd, "a.psd", turn).unwrap_err(), MISSING);
    // Save is still offered: it says why it cannot write, rather than vanishing.
    assert!(crate::psd::writable() && crate::encode::saves_back("a.psd"));
}

/// The door is the only way in: outside the tests, `magick_rust` is used only in the files that
/// pass `magick_init` first, and there every function that makes a wand or calls ImageMagick
/// starts with it (or is `magick_init` itself). A new place that called ImageMagick directly
/// would close the program on a Windows without the additional formats (delayed loading).
#[test]
fn every_call_passes_the_door() {
    const DOORS: [&str; 2] = ["src/decode/magick.rs", "src/psd.rs"];
    let started = |f: &str| ["magick_init()?", "magick_init().is_err()", "magick_door(bytes)?", "magick_door(bytes).is_err()"].iter().any(|d| f.contains(d));
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    let mut dirs = vec![root.join("src")];
    while let Some(d) = dirs.pop() {
        for e in std::fs::read_dir(d).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                dirs.push(p);
            } else if p.extension().is_some_and(|x| x == "rs") {
                files.push(p);
            }
        }
    }
    let mut wrong = Vec::new();
    for p in files {
        let rel = p.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
        let text = std::fs::read_to_string(&p).unwrap();
        // The code before the file's tests, and not a file of tests.
        let code = ["#[cfg(test)]\nmod tests", "#[cfg(test)]\npub(crate) mod tests"].iter().fold(text.as_str(), |c, t| c.split(t).next().unwrap());
        if rel.ends_with("magick_missing.rs") || rel.contains("/tests") || rel.ends_with("_tests.rs") {
            continue;
        }
        let calls = |s: &str| s.contains("magick_rust::") || s.contains("MagickWand::");
        if !DOORS.contains(&rel.as_str()) {
            if calls(code) {
                wrong.push(rel);
            }
            continue;
        }
        for f in functions(code).into_iter().filter(|f| calls(f)) {
            let name = f.split('(').next().unwrap_or_default();
            if !name.ends_with("magick_init") && !started(f) {
                wrong.push(format!("{rel}: fn {name}"));
            }
            // `psd::encode_turned` hands over a PNG it has just made, not the file.
            if hands_a_file_unseen(f) && (rel.as_str(), name) != ("src/psd.rs", "encode_turned") {
                wrong.push(format!("{rel}: fn {name}, a file's bytes without `magick_door`"));
            }
        }
    }
    assert!(wrong.is_empty(), "ImageMagick called without `magick_init` first: {wrong:?}");
}

/// The function `f` gives a file to ImageMagick, to read or to ping, without `magick_door`, which
/// keeps the Canon CR3 files from it: by any name `magick_rust` or its bindings have for it.
fn hands_a_file_unseen(f: &str) -> bool {
    let gives = ["read_image", "ping_image", "MagickReadImage", "MagickPingImage", "BlobToImage", "PingBlob", "ReadImage(", "PingImage("];
    let code: String = f.lines().filter(|l| !l.trim_start().starts_with("//")).collect();
    gives.iter().any(|g| code.contains(g)) && !code.contains("magick_door(bytes)")
}

/// The functions of `code`, each from the name after its `fn ` to the next one (the `use` lines
/// and the comments in front of the first are left out).
fn functions(code: &str) -> Vec<&str> {
    code.split("\nfn ")
        .flat_map(|s| s.split(" fn "))
        .skip(1)
        .collect()
}

/// The reverse check of the test above, on a made-up file: a function that makes a wand without
/// the door is found, one with it is not.
#[test]
fn the_door_check_finds_a_call_without_it() {
    let code = "use x;\npub fn good() {\n    magick_init()?;\n    MagickWand::new();\n}\npub(super) fn bad() {\n    MagickWand::new();\n}\n";
    let missing: Vec<&str> = functions(code).into_iter().filter(|f| f.contains("MagickWand::") && !f.contains("magick_init()?")).collect();
    assert_eq!(missing.len(), 1);
    assert!(missing[0].starts_with("bad("));
    // Started, but the file not looked at.
    assert!(hands_a_file_unseen("bad(bytes: &[u8]) {\n    magick_init()?;\n    // magick_door(bytes)\n    wand.read_image_blob(bytes)?;\n}"));
    assert!(!hands_a_file_unseen("good(bytes: &[u8]) {\n    magick_door(bytes)?;\n    wand.ping_image_blob(bytes)?;\n}"));
}
