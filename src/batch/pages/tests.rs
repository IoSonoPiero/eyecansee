//! TIFFs of several pages made here, each page of one grey and with a made-up camera of its own.

use std::io::Cursor;

use image::{DynamicImage, GrayImage, Luma};

use super::*;
use crate::batch::{Dest, Filter};
use crate::encode::{Options, Original};
use crate::transform::Op;

/// A page of `side` × half of it, all `grey`, written by "Camera `grey`".
fn page(side: u32, grey: u8) -> Vec<u8> {
    let field = exif::Field { tag: exif::Tag::Model, ifd_num: exif::In::PRIMARY, value: exif::Value::Ascii(vec![format!("Camera {grey}").into_bytes()]) };
    let image = DynamicImage::ImageLuma8(GrayImage::from_pixel(side, side / 2, Luma([grey])));
    Original::with_exif(image, crate::meta::write_exif(&[field], true)).encode(&Options { format: Format::Tiff, ..Options::default() }).unwrap()
}

/// A TIFF of a page for each of `pages`: its long side, and its grey.
pub(crate) fn tiff(pages: &[(u32, u8)]) -> Vec<u8> {
    rewrite::join(&pages.iter().map(|(side, grey)| page(*side, *grey)).collect::<Vec<_>>()).unwrap()
}

/// `bytes` with the page `n` in a compression nobody knows.
pub(crate) fn broken(mut bytes: Vec<u8>, n: usize) -> Vec<u8> {
    const COMPRESSION: [u8; 2] = 259u16.to_le_bytes();
    assert_eq!(bytes[..4], *b"II*\0");
    let at = tiff_file::pages(&mut Cursor::new(&bytes)).unwrap().list[n].at as usize;
    let entry = (0..).map(|e| at + 2 + 12 * e).find(|e| bytes[*e..e + 2] == COMPRESSION).unwrap();
    bytes[entry + 8..entry + 10].copy_from_slice(&60000u16.to_le_bytes());
    bytes
}

/// The files `job` makes of the picture `bytes`, a TIFF of several pages or not.
pub(crate) fn all(bytes: &[u8], name: &str, job: &Job) -> Result<Vec<(String, Vec<u8>)>, Error> {
    let made = match Paged::of(bytes.to_vec(), name, None, job, false) {
        Err(_) => vec![crate::batch::convert_with(bytes, name, job, &|_| None, None)?],
        Ok(p) if Paged::one_file(job) => vec![p.tiff_of(job, |_| true)?],
        Ok(p) => (0..p.pages.list.len()).map(|n| p.file_of(n, job)).collect::<Result<_, _>>()?,
    };
    Ok(made.into_iter().map(|(name, data, _)| (name, data)).collect())
}

/// The PDF `job` makes of the TIFF of several pages `bytes`.
pub(crate) fn pdf(bytes: &[u8], name: &str, job: &Job) -> Result<Vec<u8>, Error> {
    let paged = Paged::of(bytes.to_vec(), name, None, job, false).unwrap_or_else(|_| panic!("{name}: one page"));
    paged.pdf_of(job, |_| true).map(|(_, data, _)| data)
}

/// The long side, the grey and the camera of a picture.
fn seen(bytes: &[u8], name: &str) -> (u32, u8, String) {
    let image = crate::decode::decode_full(bytes, name).unwrap().to_luma8();
    let meta = crate::meta::read_file(bytes, name).unwrap();
    let camera = meta.fields.iter().find(|f| f.1 == "meta-model").map(|f| f.2.clone()).unwrap_or_default();
    (image.width().max(image.height()), image.get_pixel(0, 0)[0], camera)
}

/// The same of each page of a TIFF.
fn seen_all(bytes: &[u8]) -> Vec<(u32, u8, String)> {
    (0..rewrite::whole(bytes).unwrap()).map(|n| seen(&rewrite::one(bytes, n).unwrap(), "a.tif")).collect()
}

fn of(side: u32, grey: u8) -> (u32, u8, String) {
    (side, grey, format!("Camera {grey}"))
}

fn half(format: Option<Format>) -> Job {
    Job { format, size: Size::Percent(50), filter: Filter::Nearest, page: "pagina".into(), ..Job::default() }
}

/// Into a format of one picture: a file for each page, its number in the name, with its own
/// pixels and metadata. Until 0.79.0 the whole file was left out.
#[test]
fn a_file_for_each_page() {
    let bytes = tiff(&[(40, 10), (60, 20), (80, 30)]);
    let made = all(&bytes, "scan.tif", &Job { tag: " (50%)".into(), ..half(Some(Format::Png)) }).unwrap();
    let names: Vec<_> = made.iter().map(|m| m.0.as_str()).collect();
    assert_eq!(names, ["scan (pagina 1) (50%).png", "scan (pagina 2) (50%).png", "scan (pagina 3) (50%).png"]);
    assert_eq!(made.iter().map(|(name, data)| seen(data, name)).collect::<Vec<_>>(), [of(20, 10), of(30, 20), of(40, 30)]);
    // Under the name of another format too (#440).
    assert_eq!(all(&bytes, "scan.jpg", &half(Some(Format::Jpeg))).unwrap()[1].0, "scan (pagina 2).jpg");
}

/// Into a TIFF, asked or in its own format: one file with all the pages, each with its metadata.
#[test]
fn all_the_pages_in_one_tiff() {
    let bytes = tiff(&[(40, 10), (60, 20), (80, 30)]);
    for format in [Some(Format::Tiff), None] {
        let made = all(&bytes, "scan.tiff", &half(format)).unwrap();
        assert_eq!(made.iter().map(|m| m.0.as_str()).collect::<Vec<_>>(), [if format.is_some() { "scan.tif" } else { "scan.tiff" }]);
        assert_eq!(seen_all(&made[0].1), [of(20, 10), of(30, 20), of(40, 30)], "{format:?}");
    }
    // Resized by the long side: the pages already within it are there as they were.
    let long = |n| Job { size: Size::Long(n), tag: format!(" ({n} px)"), ..half(None) };
    let made = all(&bytes, "scan.tif", &long(60)).unwrap();
    assert_eq!((made[0].0.as_str(), seen_all(&made[0].1)), ("scan (60 px).tif", vec![of(40, 10), of(60, 20), of(60, 30)]));
    assert_eq!(all(&bytes, "scan.tif", &long(80)).unwrap_err(), (SKIP_SAME_SIZE, "scan.tif".to_string()));
}

/// A TIFF whose bytes go the other way, of 16 bits: a page copied and one made new do not fit in
/// one file as they are; they do once both are encoded again.
#[test]
fn pages_of_the_other_byte_order() {
    // Big-endian, compressed with PackBits: the crate writes only the order of the computer.
    let deep = |v: u16| DynamicImage::ImageLuma16(image::ImageBuffer::from_pixel(40, 20, Luma([v])));
    let own = [deep(0x1234), DynamicImage::ImageLuma16(image::ImageBuffer::from_pixel(80, 40, Luma([0xABCD])))];
    let pages: Vec<_> = own.iter().map(crate::tiff_file::tests::big_endian_16).collect();
    let bytes = rewrite::join(&pages).unwrap();
    assert!(bytes.starts_with(b"MM"));
    let job = Job { size: Size::Long(40), ..half(None) };
    let made = all(&bytes, "scan.tif", &job).unwrap().remove(0).1;
    let greys: Vec<_> = (0..2).map(|n| crate::decode::decode_full(&rewrite::one(&made, n).unwrap(), "a.tif").unwrap().to_luma16().get_pixel(0, 0)[0]).collect();
    assert_eq!(greys, [0x1234, 0xABCD]);
}

/// TIFEX: the new TIFFs with transparency say what their fourth channel is (ExtraSamples, 338): not
/// multiplied into the colours (2), as they are. Of one page or of several (Save as and Convert), in
/// 8 and in 16 bits, whatever the compression; one without transparency has no such tag. The pixels
/// are read back as they were.
#[test]
fn transparency_said_in_the_tiff() {
    use crate::encode::TiffCompression as C;
    use tiff::tags::Tag;
    // Red, half clear: multiplied into the colours it would be 100.
    let clear = image::Rgba([200u8, 30, 0, 128]);
    let clear = DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(8, 6, clear));
    let deep = DynamicImage::ImageRgba16(clear.to_rgba16());
    let grey = DynamicImage::ImageLumaA16(clear.to_luma_alpha16());
    let said = |bytes: &[u8]| tiff::decoder::Decoder::new(Cursor::new(bytes)).unwrap().find_tag(Tag::ExtraSamples).unwrap().map(|v| v.into_u16_vec().unwrap());
    let to = |image: &DynamicImage, tiff| Original::with_meta(image.clone(), &[]).encode(&Options { format: Format::Tiff, tiff, ..Options::default() }).unwrap();
    for image in [&clear, &deep, &grey] {
        for tiff in [C::None, C::Lzw, C::Deflate, C::PackBits] {
            let one = to(image, tiff);
            assert_eq!(said(&one), Some(vec![2]), "{:?}, {tiff:?}", image.color());
            assert_eq!(crate::decode::decode_full(&one, "a.tif").unwrap().to_rgba8(), image.to_rgba8(), "{:?}, {tiff:?}", image.color());
        }
        let pages = rewrite::join(&[to(image, C::Lzw), to(image, C::None)]).unwrap();
        let made = all(&pages, "a.tif", &Job { size: Size::Same, ..half(Some(Format::Tiff)) }).unwrap().remove(0).1;
        assert_eq!((0..2).map(|n| said(&rewrite::one(&made, n).unwrap())).collect::<Vec<_>>(), [Some(vec![2]), Some(vec![2])], "{:?}", image.color());
    }
    for image in [DynamicImage::ImageRgb8(clear.to_rgb8()), DynamicImage::ImageRgb16(clear.to_rgb16()), DynamicImage::ImageLuma8(clear.to_luma8()), DynamicImage::ImageLuma16(clear.to_luma16())] {
        let one = to(&image, C::Lzw);
        assert_eq!(said(&one), None, "{:?}", image.color());
        // What the guide says of a TIFF (`formats.md`): 16 bits stay, in greys too...
        assert_eq!(crate::decode::decode_full(&one, "a.tif").unwrap().color(), image.color());
    }
    // ... but greys with transparency become colours of 8 bits.
    assert_eq!(crate::decode::decode_full(&to(&grey, C::Lzw), "a.tif").unwrap().color(), image::ColorType::Rgba8);
}

/// `bytes` with a tag of the page `n` made one that cannot go to another file (519, the tables of
/// an old JPEG), as an empty one: the page is read from the whole file (`rewrite::alone`).
pub(crate) fn unmovable(mut bytes: Vec<u8>, n: usize) -> Vec<u8> {
    assert_eq!(bytes[..4], *b"II*\0");
    let at = tiff_file::pages(&mut Cursor::new(&bytes)).unwrap().list[n].at as usize;
    // Written again at the end, one entry longer, and the header or the page before sent there.
    let end = at + 2 + 12 * usize::from(u16::from_le_bytes([bytes[at], bytes[at + 1]]));
    let mut entries: Vec<_> = bytes[at + 2..end].chunks(12).map(<[u8]>::to_vec).collect();
    entries.push([519u16.to_le_bytes(), 4u16.to_le_bytes(), 1u16.to_le_bytes(), [0; 2], [0; 2], [0; 2]].concat());
    entries.sort_by_key(|e| u16::from_le_bytes([e[0], e[1]]));
    let to = bytes.len() as u32;
    let table = [&(entries.len() as u16).to_le_bytes()[..], &entries.concat(), &bytes[end..end + 4]].concat();
    let link = if n == 0 { 4 } else {
        let before = tiff_file::pages(&mut Cursor::new(&bytes)).unwrap().list[n - 1].at as usize;
        before + 2 + 12 * usize::from(u16::from_le_bytes([bytes[before], bytes[before + 1]]))
    };
    bytes.extend(table);
    bytes[link..link + 4].copy_from_slice(&to.to_le_bytes());
    bytes
}

/// Pages that cannot be taken out of their file as they are (an old JPEG) but are read: converted
/// as the others, each its own picture. They were all left out as "animated".
#[test]
fn pages_read_from_the_whole_file_are_converted() {
    let bytes = unmovable(unmovable(tiff(&[(40, 10), (60, 20), (80, 30)]), 1), 2);
    assert_eq!(rewrite::one(&bytes, 1), Err(tiff_file::Error::Unsupported(519)));
    assert_eq!(rewrite::one(&bytes, 2), Err(tiff_file::Error::Unsupported(519)));
    for format in [Format::Png, Format::Jpeg] {
        let made = all(&bytes, "scan.tif", &half(Some(format))).unwrap();
        let sides: Vec<_> = made.iter().map(|(name, data)| seen(data, name)).map(|s| (s.0, s.2)).collect();
        assert_eq!(sides, [of(20, 10), of(30, 20), of(40, 30)].map(|s| (s.0, s.2)), "{format:?}");
    }
    // In one TIFF, all of them; and only turned, though the pages cannot be moved.
    assert_eq!(seen_all(&all(&bytes, "scan.tif", &half(Some(Format::Tiff))).unwrap()[0].1), [of(20, 10), of(30, 20), of(40, 30)]);
    let turned = Job { size: Size::Same, turn: Turn::default().then(Op::Cw), ..half(None) };
    assert_eq!(rewrite::whole(&all(&bytes, "scan.tif", &turned).unwrap()[0].1), Ok(3));
    // Said by the work on a folder too: three files, none left out.
    let (p, saved) = worked("old", &[("scan.tif", bytes)], half(Some(Format::Jpeg)), false);
    assert_eq!((saved.len(), p.pages_left_out.lock().unwrap().len(), p.failed.lock().unwrap().len()), (3, 0, 0));
}

/// The same with true old JPEGs, that only ImageMagick reads.
#[test]
#[cfg(feature = "magick")]
fn old_jpegs_are_converted() {
    let bytes = crate::tiff_file::tests::old_jpegs(&[40, 120, 200]);
    assert_eq!(rewrite::one(&bytes, 1), Err(tiff_file::Error::Unsupported(513)));
    for format in [Format::Jpeg, Format::Png] {
        let made = all(&bytes, "fax.tif", &half(Some(format))).unwrap();
        let greys: Vec<_> = made.iter().map(|(name, data)| crate::decode::decode_full(data, name).unwrap().to_luma8().get_pixel(9, 9)[0]).collect();
        assert!(greys.len() == 3 && greys.iter().zip([40u8, 120, 200]).all(|(is, was)| is.abs_diff(was) < 4), "{format:?}: {greys:?}");
    }
}

/// Only turned, in its own format: every page turned, its data as they were.
#[test]
fn only_turned_nothing_is_encoded_again() {
    let bytes = tiff(&[(40, 10), (60, 20)]);
    let job = Job { size: Size::Same, turn: Turn::default().then(Op::Cw), tag_turned: " (ruotata)".into(), ..half(None) };
    let (name, made) = all(&bytes, "scan.tif", &job).unwrap().remove(0);
    assert_eq!((name.as_str(), &made), ("scan (ruotata).tif", &rewrite::turn(&bytes, job.turn, None).unwrap()));
    let upright = crate::decode::decode_full(&rewrite::one(&made, 1).unwrap(), "a.tif").unwrap();
    assert_eq!((upright.width(), upright.height()), (30, 60));
}

/// One page that cannot be read, or the end of the file missing: no TIFF with a page less.
#[test]
fn no_tiff_with_a_page_less() {
    let bytes = tiff(&[(40, 10), (60, 20), (80, 30)]);
    for format in [Some(Format::Tiff), None] {
        assert_eq!(all(&broken(bytes.clone(), 1), "scan.tif", &half(format)).unwrap_err(), (PAGE_NOT_MADE, "scan (pagina 2).tif".to_string()));
        let last = tiff_file::pages(&mut Cursor::new(&bytes)).unwrap().list[2].at as usize;
        assert_eq!(all(&bytes[..last + 5], "scan.tif", &half(format)).unwrap_err(), (PAGES_CUT, "scan.tif".to_string()));
        // Stopped by Cancel at the second page: nothing to write.
        let paged = Paged::of(bytes.clone(), "scan.tif", None, &half(format), false).ok().unwrap();
        assert_eq!(paged.tiff_of(&half(format), |n| n < 1).unwrap_err().0, crate::save_stop::STOPPED);
    }
}

/// A page with its small copy is one picture: converted as any other, under its own name, also
/// when the small copy comes first. Until 0.79.0 it was left out as of several pages.
#[test]
fn a_page_with_its_small_copy() {
    let (big, small) = (page(80, 30), page(8, 5));
    let bytes = tiff(&[(8, 5), (80, 30)]);
    for (first, what) in [(false, "after"), (true, "before")] {
        let bytes = if first { bytes.clone() } else { rewrite::join(&[big.clone(), small.clone()]).unwrap() };
        let bytes = crate::tiff_file::tests::reduced(bytes, usize::from(!first));
        assert_eq!(tiff_file::count(&bytes, "a.tif"), Some(1), "{what}");
        for format in [Some(Format::Png), Some(Format::Tiff), None] {
            let made = all(&bytes, "photo.tif", &half(format)).unwrap();
            assert_eq!(made.len(), 1);
            assert_eq!((made[0].0.as_str(), seen(&made[0].1, &made[0].0)), (if format == Some(Format::Png) { "photo.png" } else { "photo.tif" }, of(40, 30)), "{what}, {format:?}");
        }
    }
}

/// The whole work on a folder: `job` on `files`, into the same folder, cancelled (`cancel`) once a
/// file is saved. What it says, and the names of the new files, all whole.
fn worked(name: &str, files: &[(&str, Vec<u8>)], job: Job, cancel: bool) -> (Arc<Progress>, Vec<String>) {
    let dir = std::env::temp_dir().join(format!("eyecansee-batch-pages-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for (name, bytes) in files {
        std::fs::write(dir.join(name), bytes).unwrap();
    }
    let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
    let p = Arc::new(Progress::default());
    let to = Dest { op: op.clone(), dir: String::new(), create: false, home: false };
    let paths = files.iter().filter(|f| f.0.ends_with(".tif")).map(|f| f.0.to_string()).collect();
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let watch = async {
            while cancel && p.saved.lock().unwrap().is_empty() && !p.finished.load(Ordering::Relaxed) {
                tokio::task::yield_now().await;
            }
            p.cancel.store(cancel, Ordering::Relaxed);
        };
        tokio::join!(crate::batch::run(&op, paths, to, job, p.clone()), watch);
    });
    for name in p.saved.lock().unwrap().iter() {
        crate::decode::decode_full(&std::fs::read(dir.join(name)).unwrap(), name).unwrap();
    }
    let now = std::fs::read_dir(&dir).unwrap().count();
    assert_eq!(now, files.len() + p.saved.lock().unwrap().len(), "nothing else left there");
    std::fs::remove_dir_all(&dir).unwrap();
    let saved = p.saved.lock().unwrap().clone();
    (p, saved)
}

/// In the folder: the names taken as for any picture, the pages of one original counted as one,
/// the page that cannot be read said by its number and the others saved.
#[test]
fn pages_saved_and_counted() {
    let bytes = broken(tiff(&[(40, 10), (60, 20), (80, 30)]), 1);
    let files = [("scan.tif", bytes.clone()), ("scan (pagina 3).png", b"another file".to_vec())];
    let (p, saved) = worked("counted", &files, half(Some(Format::Png)), false);
    assert_eq!(saved, ["scan (pagina 1).png", "scan (pagina 3) (2).png"]);
    let left_out = p.pages_left_out.lock().unwrap().clone();
    assert!(matches!(&left_out[..], [(crate::fault::NOT_OPENED, d)] if d.starts_with("scan (pagina 2).tif\u{1}")), "{left_out:?}");
    assert_eq!((p.page_files.load(Ordering::Relaxed), p.paged.load(Ordering::Relaxed), p.done.load(Ordering::Relaxed)), (2, 1, 1));
    assert!(p.failed.lock().unwrap().is_empty());
    assert_eq!(p.sizes().unwrap().0, bytes.len() as u64, "the original's size once");
    // Not one page: the file is left out, as any that does not open.
    let none = broken(broken(tiff(&[(40, 10), (60, 20)]), 0), 1);
    let (p, saved) = worked("none", &[("scan.tif", none)], half(Some(Format::Png)), false);
    assert_eq!((saved.len(), p.failed.lock().unwrap().len(), p.pages_left_out.lock().unwrap().len(), p.paged.load(Ordering::Relaxed)), (0, 1, 0, 0));
    // The end of the file missing: the pages there are, and it is said.
    let whole = tiff(&[(40, 10), (60, 20), (80, 30)]);
    let last = tiff_file::pages(&mut Cursor::new(&whole)).unwrap().list[2].at as usize;
    let (p, saved) = worked("cut", &[("scan.tif", whole[..last + 5].to_vec())], half(Some(Format::Png)), false);
    assert_eq!((saved.len(), p.pages_left_out.lock().unwrap().clone()), (2, vec![(PAGES_CUT_SOME, "scan.tif".to_string())]));
    // In one TIFF: refused whole, nothing written.
    let (p, saved) = worked("refused", &[("scan.tif", bytes)], half(None), false);
    assert_eq!((saved.len(), p.failed.lock().unwrap().clone()), (0, vec![(PAGE_NOT_MADE, "scan (pagina 2).tif".to_string())]));
}

/// The pages are too many to be decoded all at once: each is looked at alone, and one too large
/// for the memory is left out as any picture.
#[test]
fn each_page_within_the_memory() {
    let bytes = tiff(&[(40, 10), (4000, 20)]);
    let job = half(Some(Format::Png));
    let mut paged = Paged::of(bytes, "scan.tif", None, &job, false).ok().unwrap();
    // A computer whose half is taken by the second page, not by the first.
    let needs = |n: usize| crate::view_memory::estimate(&rewrite::alone(&paged.bytes, n), paged.bytes.len() as u64, "a.tif", crate::view_memory::Use::Whole);
    let need = |n: usize| (0..64).map(|b| 1u64 << b).find(|ram| needs(n).over_half(0, 0, "a.tif", *ram).is_none()).unwrap();
    assert!(need(0) < need(1), "{} {}", need(0), need(1));
    paged.ram = need(0);
    assert!(paged.file_of(0, &job).is_ok());
    assert_eq!(paged.file_of(1, &job).unwrap_err(), (SKIP_TOO_LARGE, "scan (pagina 2).tif".to_string()));
    paged.anyway = true;
    assert!(paged.file_of(1, &job).is_ok());
}

/// The pages made stay in the memory until the new TIFF is put together: it is left out as soon as
/// they, with the file they make, take more than half of the memory, not when all are made.
#[test]
fn the_pages_made_within_the_memory() {
    // Sixty pages of 500 kB each once written without compression, small in the file they come from.
    let pages: Vec<_> = (0..60).map(|n| (1000, 10 + n)).collect();
    let options = Options { format: Format::Tiff, tiff: crate::encode::TiffCompression::None, ..Options::default() };
    let job = Job { format: Some(Format::Tiff), options, ..Job::default() };
    let mut paged = Paged::of(tiff(&pages), "scan.tif", None, &job, false).ok().unwrap();
    let steps = std::cell::Cell::new(0);
    let made = |paged: &Paged| {
        steps.set(0);
        paged.tiff_of(&job, |n| {
            steps.set(n + 1);
            true
        })
    };
    // Half of it holds a page, decoded and written, and not two copies of them all.
    paged.ram = 96 << 20;
    assert_eq!(made(&paged).map(|m| m.1.len()), Err((SKIP_TOO_LARGE, "scan.tif".to_string())));
    assert!((2..60).contains(&steps.get()), "stopped at page {}", steps.get());
    paged.anyway = true;
    assert_eq!(rewrite::whole(&made(&paged).unwrap().1), Ok(60));
    (paged.anyway, paged.ram) = (false, 1 << 30);
    assert!(made(&paged).is_ok());
}

/// Cancelled after the first page: the pages saved stay, whole, and the original is not done.
#[test]
fn cancelled_between_two_pages() {
    let pages: Vec<_> = (0..12).map(|n| (400, 10 + n)).collect();
    let (p, saved) = worked("cancelled", &[("scan.tif", tiff(&pages))], half(Some(Format::Png)), true);
    let count = |n: &std::sync::atomic::AtomicUsize| n.load(Ordering::Relaxed);
    assert!((1..12).contains(&saved.len()), "{saved:?}");
    assert_eq!((count(&p.page_files), count(&p.paged), count(&p.done)), (saved.len(), 0, 0));
    assert!(p.failed.lock().unwrap().is_empty() && p.pages_left_out.lock().unwrap().is_empty());
}
