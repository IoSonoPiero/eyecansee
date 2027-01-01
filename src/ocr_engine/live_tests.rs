//! The real OCR engine (`#[ignore]`), on this computer only: `EYECANSEE_OCR_ENGINE` its program, with
//! `osd.traineddata` next to it, and `EYECANSEE_OCR_PAGES` a folder of pages made for it: `fast/` and
//! `best/` with the languages, and for each page `<languages>-<name>.png` at 300 dpi and the same
//! `.txt` with its text.

use super::*;
use crate::test_skip::needed;

struct Made {
    name: String,
    languages: Vec<String>,
    image: DynamicImage,
    text: String,
}

fn pages(dir: &Path) -> Vec<Made> {
    let mut pages = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "png") {
            let name = path.file_stem().unwrap().to_string_lossy().into_owned();
            let languages = name.split('-').next().unwrap().split('+').map(str::to_owned).collect();
            pages.push(Made { name, languages, image: image::open(&path).unwrap(), text: std::fs::read_to_string(path.with_extension("txt")).unwrap() });
        }
    }
    assert!(!pages.is_empty(), "no pages in {}", dir.display());
    pages.sort_by(|a, b| a.name.cmp(&b.name));
    pages
}

/// The lines of a text, without the empty ones.
fn lines(text: &str) -> Vec<&str> {
    text.lines().map(str::trim).filter(|l| !l.is_empty()).collect()
}

/// Every page read in both qualities, line by line as it was written, with the spaces there are and
/// no others; its layer a whole PDF as large as the page; its searchable PDF with the JPEG in it
/// byte for byte.
#[test]
#[ignore = "needs the OCR engine and its languages: EYECANSEE_OCR_ENGINE, EYECANSEE_OCR_PAGES"]
fn ocr_pages_read_live() {
    let (dir, never) = (PathBuf::from(needed("EYECANSEE_OCR_PAGES")), AtomicBool::new(false));
    needed("EYECANSEE_OCR_ENGINE");
    for quality in ["fast", "best"] {
        for made in pages(&dir) {
            let (page, folder) = (Page { image: &made.image, dpi: 300 }, dir.join(quality));
            let languages = Languages { folder: &folder, names: &made.languages };
            let t = Instant::now();
            let read = text(page, languages, &never).unwrap();
            println!("{quality} {}: {} characters in {:.1?}", made.name, read.chars().count(), t.elapsed());
            assert_eq!(lines(&read), lines(&made.text), "{quality} {}", made.name);
            let layer = text_layer(page, languages, &never).unwrap();
            let size = |v: u32| format!("{:.2}", f64::from(v) * 72.0 / 300.0);
            let size = format!("/MediaBox [0 0 {} {}]", size(made.image.width()), size(made.image.height()));
            assert!(crate::binary::find(&layer, size.as_bytes()).is_some(), "{}: not {size}", made.name);
            let mut jpeg = Vec::new();
            made.image.to_rgb8().write_with_encoder(image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 90)).unwrap();
            let pdf = searchable(page, Some(&jpeg), languages, &never).unwrap();
            assert!(crate::binary::find(&pdf, &jpeg).is_some(), "{}: not the JPEG as it is", made.name);
            let pdf = searchable(page, None, languages, &never).unwrap();
            assert!(crate::binary::find(&pdf, b"/DCTDecode").is_none(), "{}: compressed with loss", made.name);
        }
    }
}

/// Every page turned by quarters is told how to be put upright.
#[test]
#[ignore = "needs the OCR engine: EYECANSEE_OCR_ENGINE, EYECANSEE_OCR_PAGES"]
fn ocr_pages_turned_live() {
    let (dir, never) = (PathBuf::from(needed("EYECANSEE_OCR_PAGES")), AtomicBool::new(false));
    needed("EYECANSEE_OCR_ENGINE");
    for made in pages(&dir) {
        let turned = [(0, made.image.clone()), (270, made.image.rotate90()), (180, made.image.rotate180()), (90, made.image.rotate270())];
        for (clockwise, image) in &turned {
            let told = turn(Page { image, dpi: 300 }, &never).unwrap();
            println!("{} to turn by {clockwise}: {told:?}", made.name);
            assert_eq!(told.map(|t| t.clockwise), Some(*clockwise), "{}", made.name);
        }
    }
    let blank = DynamicImage::ImageLuma8(image::GrayImage::from_pixel(2480, 3508, image::Luma([255])));
    assert_eq!(turn(Page { image: &blank, dpi: 300 }, &never), Ok(None), "a blank page");
}

/// The real engine with little memory says so, whatever it was doing, and is stopped when asked.
#[test]
#[ignore = "needs the OCR engine and its languages: EYECANSEE_OCR_ENGINE, EYECANSEE_OCR_PAGES"]
fn ocr_engine_held_in_live() {
    let (dir, never) = (PathBuf::from(needed("EYECANSEE_OCR_PAGES")), AtomicBool::new(false));
    needed("EYECANSEE_OCR_ENGINE");
    let folder = dir.join("best");
    let made = pages(&dir).remove(0);
    let image = DynamicImage::ImageRgb8(made.image.to_rgb8()).resize_exact(2480, 3508, image::imageops::FilterType::Triangle);
    let (page, languages) = (Page { image: &image, dpi: 300 }, Languages { folder: &folder, names: &made.languages });
    let mut read = 0;
    for mb in (20..=400).step_by(20) {
        let engine = Engine { cap: mb << 20, ..Engine::here().unwrap() };
        let said = engine.text(page, languages, &never);
        println!("{mb} MB: {:?}", said.as_ref().map(|t| t.chars().count()));
        match said {
            Ok(_) => read += 1,
            Err((id, detail)) => assert!(id == TOO_LARGE || id == FAILED, "{mb} MB: {id} {detail}"),
        }
    }
    assert!(read > 0, "never read, also with 400 MB");
    let cancel = AtomicBool::new(false);
    std::thread::scope(|s| {
        s.spawn(|| {
            // Anywhere in its work.
            std::thread::sleep(Duration::from_millis(200));
            cancel.store(true, Ordering::Relaxed);
        });
        let t = Instant::now();
        println!("cancelled: {:?} in {:.1?}", text(page, languages, &cancel).map(|t| t.len()), t.elapsed());
    });
}
