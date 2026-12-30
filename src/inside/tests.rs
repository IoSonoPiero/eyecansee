use std::io::Cursor;

use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};

use crate::encode::{Format, Options, Original};
use crate::transform::{Op, Turn};

/// A picture of `side` pixels in stripes of `colour`.
fn picture(colour: [u8; 3]) -> DynamicImage {
    DynamicImage::ImageRgb8(image::RgbImage::from_fn(32, 16, |x, _| image::Rgb(if x % 8 < 4 { colour } else { [20, 40, 60] })))
}

pub(crate) fn still(format: ImageFormat) -> Vec<u8> {
    let mut v = Vec::new();
    picture([200, 30, 30]).write_to(&mut Cursor::new(&mut v), format).unwrap();
    v
}

pub(crate) fn pages() -> Vec<u8> {
    crate::encode::tests::tiff_pages(&picture([200, 30, 30]))
}

pub(crate) fn gif() -> Vec<u8> {
    let mut v = Vec::new();
    {
        let mut e = image::codecs::gif::GifEncoder::new(&mut v);
        for c in [[255, 0, 0, 255], [0, 255, 0, 255]] {
            e.encode_frame(image::Frame::new(RgbaImage::from_pixel(32, 16, Rgba(c)))).unwrap();
        }
    }
    v
}

fn avif() -> Vec<u8> {
    Original::with_meta(picture([200, 30, 30]), &[]).encode(&Options { format: Format::Avif, ..Options::default() }).unwrap()
}

/// The still AVIF with the brand of a sequence.
fn avif_sequence() -> Vec<u8> {
    let mut v = avif();
    assert_eq!(&v[4..12], b"ftypavif");
    v[8..12].copy_from_slice(b"avis");
    v
}

/// A Motion Photo made here: a photo, then its video.
fn motion() -> Vec<u8> {
    [still(ImageFormat::Jpeg), crate::mp4::tests::video(160, 90)].concat()
}

/// A photo with an MPF segment and something after its end (a depth map, for one).
fn mpf() -> Vec<u8> {
    let mut v = still(ImageFormat::Jpeg);
    v.splice(2..2, [&[0xFF, 0xE2, 0, 10][..], b"MPF\0II*\0"].concat());
    [v.as_slice(), &[7; 500]].concat()
}

const NAMES: [&str; 12] = ["a.jpg", "a.jfif", "a.png", "a.webp", "a.tif", "a.gif", "a.avif", "a.bmp", "a.qoi", "a.psd", "a.heic", "a.tga"];

/// The file written over the original by the editor (a crop, Overwrite).
fn overwritten(bytes: &[u8], name: &str) -> Result<Vec<u8>, String> {
    use crate::edit::{doc::Doc, save};
    if save::animated(bytes, name) {
        return Err("not opened by the editor".into());
    }
    Format::of_file(&crate::inside::real_name(bytes, name)).ok_or("Overwrite off")?;
    let image = crate::decode::decode_full(bytes, name)?;
    let mut doc = Doc::new(image.width(), image.height(), None);
    doc.crop = crate::rotate::Crop::centred(16.0, 8.0);
    let original = Original::with_meta_beside(image, bytes, name, None);
    let keep = crate::meta_strip::Keep::All;
    save::plan_keeping(&doc, &original, bytes, name, "edited", &[], keep).map_err(|e| e.0)?;
    save::save_keeping(&doc, &original, bytes, name, &crate::decode::usvg_options(), keep).map_err(|e| e.0.to_string())
}

/// What Save writes in the viewer and in the grid after a quarter turn.
fn turned(bytes: &[u8], name: &str) -> Result<Vec<u8>, String> {
    let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
    let turn = Turn::default().then(Op::Cw);
    rt.block_on(crate::replace::turned_bytes(bytes.to_vec(), name, turn, None)).map(|r| r.0).map_err(|e| format!("{e:?}"))
}

fn converted(bytes: &[u8], name: &str, format: Option<Format>) -> Result<Vec<u8>, String> {
    let job = crate::batch::Job { format, size: crate::batch::Size::Percent(50), ..Default::default() };
    // A TIFF of several pages in another format: a file for each, so the pages are all there.
    let made = crate::batch::pages::tests::all(bytes, name, &job).map_err(|e| format!("{e:?}"))?;
    let every = Some(made.len()) == crate::tiff_file::count(bytes, name);
    Ok(if made.len() > 1 && every { bytes.to_vec() } else { made.into_iter().next().unwrap().1 })
}

/// The files with more than one picture, each of its own format.
fn files_of_several() -> [(&'static str, Vec<u8>); 5] {
    let apng = crate::encode::tests::apng(&still(ImageFormat::Png));
    let webp = crate::encode::tests::animated_webp(&DynamicImage::new_rgb8(8, 8));
    [("TIFF", pages()), ("GIF", gif()), ("APNG", apng), ("WebP", webp), ("AVIF", avif_sequence())]
}

/// #440: pages and animations under any name, right or wrong: they open, and nothing writes their
/// first picture alone, over the original (the editor's Overwrite, Save after a turn) or in a new
/// file (Convert to another format, resized in their own). Until 0.78.0 a TIFF of several pages
/// called ".jpg" was overwritten with one page by the editor, ".bmp" by Save too.
#[test]
fn pages_and_animations_not_lost_under_any_name() {
    let mut lost = Vec::new();
    for (what, bytes) in files_of_several() {
        for name in NAMES {
            assert!(crate::decode::decode_full(&bytes, name).is_ok(), "{what} called {name} opens");
            let made = [("overwrite", overwritten(&bytes, name)), ("save", turned(&bytes, name)), ("convert", converted(&bytes, name, Some(Format::Png))), ("resize", converted(&bytes, name, None))];
            // What is written has them all: the pages of a TIFF (#439).
            let kept = |out: &[u8]| crate::tiff_file::count(out, "a.tif").is_some_and(|n| Some(n) == crate::tiff_file::count(&bytes, "a.tif"));
            lost.extend(made.iter().filter(|m| m.1.as_ref().is_ok_and(|out| !kept(out))).map(|m| format!("{what} called {name}: {}", m.0)));
        }
    }
    assert!(lost.is_empty(), "{} ways to lose them:\n{}", lost.len(), lost.join("\n"));
    for (what, bytes) in files_of_several() {
        assert!(NAMES.iter().all(|name| crate::edit::save::animated(&bytes, name)), "{what}");
        assert!(NAMES.iter().all(|name| crate::tiff_file::is_paged(&bytes, name) == (what == "TIFF")), "{what}: its pages");
    }
}

/// The EXIF of a made-up camera.
const CAMERA: &str = "Fake Camera";

fn exif() -> Option<Vec<u8>> {
    let field = exif::Field { tag: exif::Tag::Model, ifd_num: exif::In::PRIMARY, value: exif::Value::Ascii(vec![CAMERA.as_bytes().to_vec()]) };
    crate::meta::write_exif(&[field], true)
}

/// Pictures of one format each, with EXIF where it holds one, and their right name.
fn singles() -> Vec<(&'static str, Vec<u8>)> {
    let made = |format| Original::with_exif(picture([200, 30, 30]), exif()).encode(&Options { format, ..Options::default() }).unwrap();
    let formats = [("a.jpg", Format::Jpeg), ("a.png", Format::Png), ("a.webp", Format::Webp), ("a.tif", Format::Tiff), ("a.gif", Format::Gif), ("a.avif", Format::Avif), ("a.bmp", Format::Bmp), ("a.qoi", Format::Qoi)];
    formats.map(|(name, f)| (name, made(f))).into()
}

/// The same results under `name` as under the right one: byte for byte, or refused for the same
/// reason (the errors hold the name).
fn same(a: &Result<Vec<u8>, String>, b: &Result<Vec<u8>, String>) -> bool {
    let why = |e: &str| e.split('"').nth(1).unwrap_or(e).to_string();
    match (a, b) {
        (Ok(a), Ok(b)) => a == b,
        (Err(a), Err(b)) => why(a) == why(b),
        _ => false,
    }
}

/// Piero, 12/12 (#440): a picture under the name of another format (a JPEG called ".png") is
/// edited, turned, saved and converted as under its own: written in its real format, its
/// metadata kept. Until 0.78.0 refused as "animated", or written in the format of its name.
#[test]
fn single_pictures_as_under_their_right_name() {
    for (right, bytes) in singles() {
        let format = Format::of_file(right).unwrap();
        let own = [overwritten(&bytes, right), turned(&bytes, right), converted(&bytes, right, Some(Format::Png)), converted(&bytes, right, None)];
        for name in NAMES {
            let got = [overwritten(&bytes, name), turned(&bytes, name), converted(&bytes, name, Some(Format::Png)), converted(&bytes, name, None)];
            for (what, (got, own)) in ["overwrite", "save", "convert", "resize"].iter().zip(got.iter().zip(&own)) {
                assert!(own.is_ok(), "{right}: {what}: {own:?}");
                assert!(same(got, own), "{right} called {name}: {what}");
            }
            for out in [&got[0], &got[1], &got[3]] {
                let out = out.as_ref().unwrap();
                assert_eq!(Format::of_file(&crate::inside::real_name(out, name)), Some(format), "{right} called {name}: written in its own format");
                assert!(!format.holds_meta() || crate::binary::find(out, CAMERA.as_bytes()).is_some(), "{right} called {name}: its EXIF kept");
            }
        }
    }
}

/// #440: what EyeCanSee does not write (HEIC, RAW, JPEG XL, PSD in the editor, a drawing) under
/// the name of a format it writes is not written over with another, as under its own.
#[test]
fn formats_not_written_never_replaced() {
    let mut heic = avif();
    // Only its brand: enough to tell, and to be refused before it is read.
    heic[8..12].copy_from_slice(b"heic");
    let files: [(&str, Vec<u8>); 7] = [
        ("a.heic", heic),
        ("a.cr2", b"II*\0\x10\0\0\0CR\x02\0".to_vec()),
        ("a.dng", raw(50706, 1)),
        ("a.nef", raw(262, 32803)),
        ("a.raf", b"FUJIFILMCCD-RAW 0201".to_vec()),
        ("a.jxl", vec![0xFF, 0x0A, 0, 0]),
        ("a.svg", b"<svg xmlns='http://www.w3.org/2000/svg' width='9' height='9'/>".to_vec()),
    ];
    for (right, bytes) in files {
        assert_eq!(crate::inside::real_name(&bytes, right), right);
        for name in ["a.jpg", "a.png", "a.webp", "a.tif", "a.gif", "a.avif", "a.bmp", "a.qoi", "a.psd"] {
            let real = crate::inside::real_name(&bytes, name);
            assert!(!crate::encode::saves_back(&real), "{right} called {name}: {real}");
            assert!(turned(&bytes, name).is_err_and(|e| e.contains("save-skipped")), "{right} called {name}");
            assert!(converted(&bytes, name, None).is_err_and(|e| e.contains("batch-skip-format")), "{right} called {name}");
        }
    }
}

/// A TIFF of one directory with the number `value` in its tag `tag`, under its first one.
fn raw(tag: u16, value: u16) -> Vec<u8> {
    let entry = |tag: u16, value: u16| [&tag.to_le_bytes()[..], &3u16.to_le_bytes(), &1u32.to_le_bytes(), &value.to_le_bytes(), &[0, 0]].concat();
    let directory = |entry: Vec<u8>| [&1u16.to_le_bytes()[..], &entry, &[0; 4]].concat();
    let under = [&330u16.to_le_bytes()[..], &4u16.to_le_bytes(), &1u32.to_le_bytes(), &26u32.to_le_bytes()].concat();
    [b"II*\0\x08\0\0\0".to_vec(), directory(under), directory(entry(tag, value))].concat()
}

/// The files whose name is right, or may be, keep it: also the names several formats share.
#[test]
fn right_names_kept() {
    let jpeg = still(ImageFormat::Jpeg);
    for (bytes, names) in [(&jpeg, &["a.JPG", "a.jpeg", "a.jpe", "a.jfif", "a.mpo", "a.jps", "photo", ""][..]), (&avif(), &["a.avif", "a.heif", "a.HIF"]), (&pages(), &["a.tif", "a.TIFF", "a.dng", "a.NEF", "a.cr2", "a.arw"]), (&vec![], &["a.jpg"])] {
        for name in names {
            assert_eq!(crate::inside::real_name(bytes, name), *name);
        }
    }
    // A RAW photo by its name is not a file of several pages, its previews apart (#215).
    assert!(!crate::edit::save::animated(&pages(), "a.nef") && crate::edit::save::animated(&pages(), "a.tif"));
    // A folder with a dot, and the rest of the name as it was.
    assert_eq!(crate::inside::real_name(&jpeg, "p.q/My.Photo.PNG"), "p.q/My.Photo.jpg");
}

/// A JPEG called as a RAW photo is a JPEG, but not what may be a RAW that starts as one: that of a
/// Konica Minolta DiMAGE G600, one with data after the picture that nobody knows, one without an
/// end. Those are not written over.
#[test]
fn raw_that_starts_as_a_jpeg_kept() {
    let jpeg = still(ImageFormat::Jpeg);
    let after = |data: &[u8]| [&jpeg[..], data].concat();
    let ours = [jpeg.clone(), after(&[0; 64]), after(&[&[1; 100][..], b"SEFT"].concat()), motion(), mpf(), jpeg.iter().copied().cycle().take(256).collect()];
    for (n, bytes) in ours.iter().enumerate() {
        assert_eq!(crate::inside::real_name(bytes, "a.nef"), "a.jpg", "{n}");
    }
    // As rawler reads it: a JPEG up to its EXIF, then the sensor's data, 16 bits each.
    let exif = crate::meta::write_exif(&[exif::Field { tag: exif::Tag::Model, ifd_num: exif::In::PRIMARY, value: exif::Value::Ascii(vec![b"DiMAGE G600".to_vec()]) }], true).unwrap();
    let minolta = [&[0xFF, 0xD8, 0xFF, 0xE1][..], &(exif.len() as u16 + 8).to_be_bytes(), b"Exif\0\0", &exif, &[0x12, 0x34].repeat(500)].concat();
    let cut = jpeg[..jpeg.len() - 2].to_vec();
    for (what, bytes) in [("the Minolta", minolta), ("data after it", after(&[7; 500])), ("cut", cut)] {
        for name in ["a.mrw", "a.nef", "a.raw"] {
            assert_eq!(crate::inside::real_name(&bytes, name), name, "{what}");
            assert!(turned(&bytes, name).is_err_and(|e| e.contains("save-skipped")), "{what} called {name}");
            assert!(converted(&bytes, name, None).is_err_and(|e| e.contains("batch-skip-format")), "{what} called {name}");
        }
    }
}

/// #440: a phone photo with a video or other pictures after it, under any name as under its own:
/// the video turned with it, refused with other pictures, saying why; the editor's confirmation
/// says what goes; Convert, a new file, takes the picture alone.
#[test]
fn what_a_photo_carries_not_lost_under_another_name() {
    for (what, bytes, video) in [("video", motion(), true), ("pictures", mpf(), false)] {
        let own = [overwritten(&bytes, "a.jpg"), turned(&bytes, "a.jpg"), converted(&bytes, "a.jpg", Some(Format::Png)), converted(&bytes, "a.jpg", None)];
        assert_eq!(own.each_ref().map(Result::is_ok), [true, video, true, true], "{what}");
        for name in NAMES {
            let got = [overwritten(&bytes, name), turned(&bytes, name), converted(&bytes, name, Some(Format::Png)), converted(&bytes, name, None)];
            assert!(got.iter().zip(&own).all(|(a, b)| same(a, b)), "{what}, called {name}");
            assert!(got[1].as_ref().map_or(!video, |out| crate::binary::find(out, b"moov").is_some()), "{what}, called {name}: the video");
            let image = crate::decode::decode_full(&bytes, name).unwrap();
            let mut doc = crate::edit::doc::Doc::new(32, 16, None);
            doc.crop = crate::rotate::Crop::centred(16.0, 8.0);
            let plan = crate::edit::save::plan(&doc, &Original::with_meta(image, &[]), &bytes, name, "edited", &[]).unwrap();
            assert_eq!((plan.format, plan.beyond.video), (Format::Jpeg, video), "{what}, called {name}: said");
            // A copy keeps the extension of its original.
            assert_eq!(plan.name.rsplit_once('.').unwrap().1, name.rsplit_once('.').unwrap().1);
        }
    }
}

/// Why Save refuses, from what the file is and not from its name.
#[test]
fn the_reason_is_what_it_holds() {
    for name in NAMES {
        for (bytes, format) in [(gif(), Format::Gif), (mpf(), Format::Jpeg)] {
            let e = turned(&bytes, name).unwrap_err();
            assert!(e.contains(&format!("{name}\\u{{1}}a.")), "{e}");
            assert_eq!(Format::of_file(e.trim_end_matches(['"', ')'])), Some(format), "{e}");
        }
    }
}

/// The camera files of the private collection, under the name of a JPEG: RAW photos all the same.
/// `EYECANSEE_RAW=/folder cargo test raw_photos_by_content_live -- --ignored --nocapture`
#[test]
#[ignore = "RAW files of the private collection: EYECANSEE_RAW"]
fn raw_photos_by_content_live() {
    let dir = std::path::PathBuf::from(std::env::var("EYECANSEE_RAW").expect("EYECANSEE_RAW not set"));
    for file in std::fs::read_dir(dir).unwrap().flatten().filter(|f| crate::decode::is_raw(&f.file_name().to_string_lossy())) {
        let bytes = std::fs::read(file.path()).unwrap();
        let start = std::time::Instant::now();
        let real = crate::inside::real_name(&bytes, "a.jpg");
        println!("{:?}: {real} in {:?}", file.file_name(), start.elapsed());
        assert!(crate::decode::is_raw(&real), "{:?}: {real}", file.file_name());
    }
}

/// A BigTIFF is never taken for a RAW photo (#439): its first pixels, read as the directory of a
/// small TIFF, may say "a sensor's" (here made to).
#[test]
fn big_tiff_is_no_raw_photo() {
    let mut out = Cursor::new(Vec::new());
    let mut enc = tiff::encoder::TiffEncoder::new_big(&mut out).unwrap();
    // As the entries from byte 10, each PhotometricInterpretation (262), one SHORT, 32803.
    let entry = [6u8, 1, 3, 0, 1, 0, 0, 0, 0x23, 0x80, 0, 0];
    let pixels: Vec<u8> = (0..64 * 64).map(|n| entry[(n + 6) % 12]).collect();
    enc.write_image::<tiff::encoder::colortype::Gray8>(64, 64, &pixels).unwrap();
    let bytes = out.into_inner();
    assert_eq!(bytes[16..22], pixels[..6], "the pixels come first");
    for name in ["a.tif", "a.jpg"] {
        assert!(super::real_name(&bytes, name).ends_with(".tif"), "{name}: {}", super::real_name(&bytes, name));
        assert_eq!(crate::decode::decode_full(&bytes, name).unwrap().to_luma8().as_raw(), &pixels);
        assert_eq!(crate::tiff_file::count(&bytes, name), Some(1));
    }
}

/// A directory of 2000 fields, each of 32 directories below it, all that directory itself: the
/// places still to look at stay few (they were 512 KB more at each directory read).
#[test]
fn directories_below_kept_few() {
    use crate::raw_size::tests::directory;
    let fields: Vec<_> = (0..2000).map(|_| (330, 4, 32, 8 + 2 + 2000 * 12 + 4)).collect();
    let file = [&b"II*\0\x08\0\0\0"[..], &directory(&fields, 0), &8u32.to_le_bytes().repeat(32)].concat();
    let (raw, most) = crate::test_alloc::peak(|| super::raw_tiff(&file));
    assert!(!raw && most < 64 << 10, "{most} bytes held");
}
