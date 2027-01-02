//! The work of the OCR with the real engines (`#[ignore]`): `EYECANSEE_PDF_ENGINE`, the PDF engine 1.7;
//! `EYECANSEE_OCR_ENGINE`, the OCR engine; `EYECANSEE_OCR_PAGES`, the folder of `ocr_pages_read_live`,
//! of which `fast/eng.traineddata` and `eng-page.png`, a page of made-up text at 300 dpi.

use std::path::Path;
use std::sync::Arc;

use image::DynamicImage;

use super::*;
use crate::encode::{Original, pdf::Document};
use crate::pdf::OnDisk;
use crate::pdf_pages::remade::{Opened, Place, write_new};
use crate::pdf_text::{TextAnswer, TextAsk};
use crate::source::{Deletion, Store};
use crate::test_folders::Scratch;
use crate::test_skip::needed;
use crate::transform::{Op, Turn};

/// Words of the page, one in each of four lines.
const WORDS: [&str; 4] = ["window", "imaginary", "platform", "complains"];

fn reader(folder: std::path::PathBuf) -> Reader {
    Reader { engine: Engine::here().unwrap(), folder, names: vec!["eng".into()], turn: true, at_once: 3, free: crate::thumb_memory::free }
}

/// Where each of `WORDS` is on the page `n`, in points from the top left: all its places.
fn places(pdf: &OnDisk, n: u32) -> Vec<Vec<[f32; 4]>> {
    let find = |word: &str| match pdf.text(&TextAsk::Find { first: n, count: 1, query: word.into() }).unwrap() {
        TextAnswer::Found(Some(found)) => found.pages[0].hits.iter().map(|h| h.boxes[0]).collect(),
        _ => panic!("no answer"),
    };
    WORDS.map(find).to_vec()
}

fn near(a: &[Vec<[f32; 4]>], b: &[Vec<[f32; 4]>]) -> bool {
    a.iter().zip(b).all(|(a, b)| a.len() == b.len() && a.iter().flatten().zip(b.iter().flatten()).all(|(a, b)| (a - b).abs() < 3.0))
}

/// How far the page `n` is from `page`, as the eye sees them: the mean difference of their greys.
fn apart(pdf: &OnDisk, n: u32, page: &DynamicImage) -> f64 {
    let seen = DynamicImage::from(pdf.page(n, 800).unwrap()).to_luma8();
    let page = page.resize_exact(seen.width(), seen.height(), image::imageops::FilterType::Triangle).to_luma8();
    seen.pixels().zip(page.pixels()).map(|(a, b)| f64::from(a.0[0].abs_diff(b.0[0]))).sum::<f64>() / f64::from(seen.width() * seen.height())
}

/// How dark the page is, from 0 to 1, in the boxes `at` (points): under the words there is ink.
fn ink(page: &DynamicImage, at: &[[f32; 4]]) -> f64 {
    let (page, px) = (page.to_luma8(), |v: f32| (v * 300.0 / 72.0) as u32);
    let (mut dark, mut all) = (0.0, 0.0);
    for b in at {
        for y in px(b[1])..px(b[3]).min(page.height()) {
            for x in px(b[0])..px(b[2]).min(page.width()) {
                dark += f64::from(255 - page.get_pixel(x, y).0[0]) / 255.0;
                all += 1.0;
            }
        }
    }
    dark / all
}

/// The photo of the page in each of the eight orientations of the EXIF: in its PDF the JPEG is byte for
/// byte, the page upright, its words where they are seen, and what its sidecar says.
fn photos(page: &DynamicImage, reader: &Reader, dir: &Path) {
    let all = (1..=8).map(|o| (o, Turn::from_orientation(image::metadata::Orientation::from_exif(o).unwrap())));
    let mut upright = None;
    for (orientation, turn) in all.clone() {
        let (_, back) = all.clone().find(|(_, back)| turn.after(*back).is_none()).unwrap();
        let stored = back.turned(page).unwrap_or_else(|| page.clone());
        let mut photo = Picture::made_up(crate::ocr_engine::tests::jpeg(&stored, Some(orientation.into())), "made-up.jpg", Turn::default());
        photo.sidecar = Some(br#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title><rdf:Alt><rdf:li xml:lang="x-default">A made-up title</rdf:li></rdf:Alt></dc:title></rdf:Description></rdf:RDF></x:xmpmeta>"#.to_vec());
        let p = Progress::default();
        let made = photo.searchable(reader, &p).unwrap();
        assert_eq!((made.read, made.turned, made.unread.len(), p.pages()), (1, 0, 0, (1, 1)), "orientation {orientation}");
        assert!(crate::binary::find(&made.bytes, &photo.bytes).is_some(), "orientation {orientation}: not the JPEG as it is");
        assert!(crate::binary::find(&made.bytes, b"A made-up title").is_some(), "orientation {orientation}: without its metadata");
        let file = dir.join(format!("photo {orientation}.pdf"));
        std::fs::write(&file, made.bytes).unwrap();
        let pdf = OnDisk::local(file);
        let (off, at) = (apart(&pdf, 0, page), places(&pdf, 0));
        println!("orientation {orientation}: {off:.2} from the page, {:?} places", at.iter().map(Vec::len).collect::<Vec<_>>());
        assert!(off < 6.0, "orientation {orientation}: {off} from the page as it is seen");
        assert!(at.iter().all(|a| !a.is_empty()), "orientation {orientation}: {at:?}");
        assert!(ink(page, &at.concat()) > 2.0 * ink(page, &[[0.0, 0.0, 595.0, 842.0]]), "orientation {orientation}: no words there");
        let upright = upright.get_or_insert_with(|| at.clone());
        assert!(near(&at, upright), "orientation {orientation}: {at:?}, not {upright:?}");
    }
}

/// A scanned PDF of three pages, the first on its side and the second blank: put upright and given its
/// text, beside and in its place; read again there is nothing to find in the blank one.
fn scanned(page: &DynamicImage, reader: &Reader, dir: &Path) {
    let mut doc = Document::new();
    let blank = DynamicImage::new_luma8(2480, 3508);
    let blank = { let mut b = blank; b.invert(); b };
    for image in [page.rotate90(), blank, page.clone()] {
        let original = Original::with_meta(image, &[]);
        doc.add(original.scan_page(&original.image, None, Turn::default(), 300).unwrap()).unwrap();
    }
    let bytes = doc.finish().unwrap();
    std::fs::write(dir.join("scan.pdf"), &bytes).unwrap();
    let store = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
    let scan = |save| {
        let doc = OnDisk::local(dir.join("scan.pdf")).opened().unwrap().1;
        let place = Place { path: "scan.pdf".into(), base: dir.to_string_lossy().into_owned(), store: store.clone() };
        Scan { from: Opened { place, seen: doc.file.seen(), doc: Arc::new(doc) }, skip: true, save, rule: true }
    };
    let check = |name: &str| {
        let pdf = OnDisk::local(dir.join(name));
        for n in [0, 2] {
            let (off, at) = (apart(&pdf, n, page), places(&pdf, n));
            assert!(off < 6.0 && at.iter().all(|a| !a.is_empty()), "{name}, page {}: {off}, {at:?}", n + 1);
        }
        assert!(near(&places(&pdf, 0), &places(&pdf, 2)), "{name}: the words of the page that was on its side");
    };
    let (beside_it, p) = (scan(Save::Beside), Progress::default());
    let start = std::time::Instant::now();
    let made = beside_it.make(reader, &p).unwrap();
    println!("scan: {} pages read, {} turned, in {:.1?}", made.read, made.turned, start.elapsed());
    assert_eq!((made.read, made.skipped, made.turned, made.unread.len()), (2, 0, 1, 0));
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let new = rt.block_on(write_new(beside(&beside_it.from.place, &crate::i18n::I18n::new("en")), made.bytes, &p.stop)).unwrap();
    assert_eq!(new, "scan (with text).pdf");
    check(&new);
    assert!(std::fs::read(dir.join("scan.pdf")).unwrap() == bytes, "the original changed");
    let over = scan(Save::Replace);
    let made = over.make(reader, &Progress::default()).unwrap();
    rt.block_on(over.from.replace(made.bytes.into(), Deletion::TrashFolder)).map_err(|e| e.0).unwrap();
    check("scan.pdf");
    assert_eq!(scan(Save::Beside).make(reader, &Progress::default()).unwrap_err().error.0, NO_TEXT);
}

#[test]
#[ignore = "needs the PDF engine 1.7 and the OCR engine: EYECANSEE_PDF_ENGINE, EYECANSEE_OCR_ENGINE, EYECANSEE_OCR_PAGES"]
fn ocr_job_live() {
    needed("EYECANSEE_PDF_ENGINE");
    needed("EYECANSEE_OCR_ENGINE");
    let pages = std::path::PathBuf::from(needed("EYECANSEE_OCR_PAGES"));
    let (page, reader, dir) = (image::open(pages.join("eng-page.png")).unwrap(), reader(pages.join("fast")), Scratch::new("eyecansee-ocr-job-live"));
    // A part of it, as seen turned by the viewer: its first line.
    let mut png = std::io::Cursor::new(Vec::new());
    page.rotate270().write_to(&mut png, image::ImageFormat::Png).unwrap();
    let photo = Picture::made_up(png.into_inner(), "made-up.png", Turn::default().then(Op::Cw));
    let whole = photo.text(None, None, &reader, &Progress::default()).unwrap();
    assert!(WORDS.iter().all(|w| whole.contains(w)), "{whole}");
    let part = photo.text(None, Some([0.0, 0.0, 1.0, 0.25]), &reader, &Progress::default()).unwrap();
    assert!(part.contains("window") && part.len() < whole.len() / 2, "{part}");
    scanned(&page, &reader, &dir);
    photos(&page, &reader, &dir);
    [2, 3].iter().for_each(|by| small(&page, *by, &reader, &dir));
}

/// The page `by` times smaller, which is told to the engine at a lower resolution than its page in the PDF has,
/// and then its lower half in a light shadow, which is read larger: in its PDF the picture as it was, and the
/// words where there is ink, the same with the shadow and without.
fn small(page: &DynamicImage, by: u32, reader: &Reader, dir: &Path) {
    let even = page.resize_exact(page.width() / by, page.height() / by, image::imageops::FilterType::Triangle).to_luma8();
    let (mut page, middle, seen) = (even.clone(), even.height() / 2, DynamicImage::from(even.clone()));
    page.enumerate_pixels_mut().filter(|(_, y, _)| *y > middle).for_each(|(.., p)| p.0[0] = (u16::from(p.0[0]) * 7 / 10) as u8);
    let [plain, shaded] = [("even", even), ("shaded", page)].map(|(name, page)| {
        let photo = Picture::made_up(crate::ocr_engine::tests::jpeg(&page.into(), None), "made-up.jpg", Turn::default());
        let made = photo.searchable(reader, &Progress::default()).unwrap();
        assert!(crate::binary::find(&made.bytes, &photo.bytes).is_some(), "{name}: not the JPEG as it is");
        let file = dir.join(format!("small {name}.pdf"));
        std::fs::write(&file, made.bytes).unwrap();
        places(&OnDisk::local(file), 0)
    });
    println!("small: {plain:?}, shaded {shaded:?}");
    assert!(plain.iter().all(|a| !a.is_empty()) && near(&plain, &shaded), "{plain:?}, shaded {shaded:?}");
    assert!(ink(&seen, &plain.concat()) > 2.0 * ink(&seen, &[[0.0, 0.0, 595.0, 842.0]]), "no words there: {plain:?}");
}

/// Made-up lines, for a page drawn by the test.
const LINES: [&str; 8] = [
    "The made up garden opens every morning",
    "with seven yellow chairs near the fountain",
    "where nobody ever reads the newspaper",
    "because the wind carries every page away",
    "Later the invented gardener waters the roses",
    "and counts the wooden boxes under the stairs",
    "before closing the little green door",
    "until another imaginary summer arrives",
];

/// A clean scan, at 300 dpi and at 150, loses no line: each has nearly all its words.
#[test]
#[ignore = "needs the OCR engine: EYECANSEE_OCR_ENGINE, EYECANSEE_OCR_PAGES"]
fn ocr_clean_scan_live() {
    needed("EYECANSEE_OCR_ENGINE");
    let pages = std::path::PathBuf::from(needed("EYECANSEE_OCR_PAGES"));
    let (page, reader) = (image::open(pages.join("eng-page.png")).unwrap(), reader(pages.join("fast")));
    let written = std::fs::read_to_string(pages.join("eng-page.txt")).unwrap();
    let lines = |text: &str| text.lines().filter(|l| !l.trim().is_empty()).map(str::to_string).collect::<Vec<_>>();
    for image in [page.clone(), page.resize_exact(page.width() / 2, page.height() / 2, image::imageops::FilterType::Triangle)] {
        let mut png = std::io::Cursor::new(Vec::new());
        image.write_to(&mut png, image::ImageFormat::Png).unwrap();
        let read = lines(&Picture::made_up(png.into_inner(), "made-up.png", Turn::default()).text(None, None, &reader, &Progress::default()).unwrap());
        let written = lines(&written);
        println!("{} × {}: {} lines of {}", image.width(), image.height(), read.len(), written.len());
        assert_eq!(read.len(), written.len());
        for (read, written) in read.iter().zip(&written) {
            let found = written.split_whitespace().filter(|w| read.split_whitespace().any(|r| r == *w)).count();
            assert!(found * 10 >= written.split_whitespace().count() * 9, "{written:?} read as {read:?}");
        }
    }
}

/// A page small as a photo, its lower half in shadow: read whole.
#[test]
#[ignore = "needs the OCR engine: EYECANSEE_OCR_ENGINE, EYECANSEE_OCR_PAGES"]
fn ocr_in_shadow_live() {
    needed("EYECANSEE_OCR_ENGINE");
    let reader = reader(std::path::PathBuf::from(needed("EYECANSEE_OCR_PAGES")).join("fast"));
    let lines: String = LINES.iter().enumerate().map(|(n, line)| format!(r#"<text x="90" y="{}">{line}</text>"#, 200 + n * 180)).collect();
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="1240" height="1754"><rect width="1240" height="1754" fill="white"/><g font-family="sans-serif" font-size="40">{lines}</g><rect y="820" width="1240" height="934" opacity="0.7"/></svg>"#
    );
    let mut png = std::io::Cursor::new(Vec::new());
    crate::decode::decode_full(svg.as_bytes(), "made-up.svg").unwrap().write_to(&mut png, image::ImageFormat::Png).unwrap();
    let photo = Picture::made_up(png.into_inner(), "made-up.png", Turn::default());
    // A capital where there is none is a word read all the same.
    let all: Vec<&str> = LINES.iter().flat_map(|l| l.split(' ')).collect();
    let start = std::time::Instant::now();
    let text = photo.text(None, None, &reader, &Progress::default()).unwrap();
    println!("in {:.1?}", start.elapsed());
    let lost: Vec<_> = all.iter().filter(|w| !text.split_whitespace().any(|t| t.eq_ignore_ascii_case(w))).collect();
    assert!(lost.is_empty(), "{lost:?} lost of {}", all.len());
}

/// A blue page as large as three screens, every other line of it nearly of its colour and the others white: all
/// are read, each in its place, as text and in the PDF, where a word of each faint line is over it. On the two
/// larger screens the second reading is told otherwise (`ocr_engine::faint`).
#[test]
#[ignore = "needs the PDF engine 1.7 and the OCR engine: EYECANSEE_PDF_ENGINE, EYECANSEE_OCR_ENGINE, EYECANSEE_OCR_PAGES"]
fn ocr_faint_lines_live() {
    needed("EYECANSEE_PDF_ENGINE");
    needed("EYECANSEE_OCR_ENGINE");
    let reader = reader(std::path::PathBuf::from(needed("EYECANSEE_OCR_PAGES")).join("fast"));
    let place = |n: usize| 120 + n * 100;
    let colour = |n: usize| if n % 2 == 1 { "#4468a8" } else { "white" };
    let lines: String = LINES.iter().enumerate().map(|(n, line)| format!(r#"<text x="90" y="{}" fill="{}">{line}</text>"#, place(n), colour(n))).collect();
    let dir = Scratch::new("eyecansee-ocr-faint-live");
    for (w, h) in [(1600, 900), (2560, 1440), (3840, 2160)] {
        let svg = format!(r##"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 1600 900"><rect width="1600" height="900" fill="#204080"/><g font-family="sans-serif" font-size="28">{lines}</g></svg>"##);
        let mut png = std::io::Cursor::new(Vec::new());
        crate::decode::decode_full(svg.as_bytes(), "made-up.svg").unwrap().write_to(&mut png, image::ImageFormat::Png).unwrap();
        let photo = Picture::made_up(png.into_inner(), "made-up.png", Turn::default());
        let text = photo.text(None, None, &reader, &Progress::default()).unwrap();
        println!("{text}");
        assert_eq!(text.lines().filter(|l| !l.is_empty()).collect::<Vec<_>>(), LINES, "{w} pixels");
        let file = dir.join(format!("faint {w}.pdf"));
        std::fs::write(&file, photo.searchable(&reader, &Progress::default()).unwrap().bytes).unwrap();
        let pdf = OnDisk::local(file.clone());
        let high = f64::from(OnDisk::local(file).opened().unwrap().1.sizes[0][1]);
        // The first line and the last, which are white, and the faint ones.
        for (n, word) in [(0, "opens"), (1, "seven"), (3, "carries"), (5, "counts"), (7, "imaginary"), (6, "closing")] {
            let TextAnswer::Found(Some(found)) = pdf.text(&TextAsk::Find { first: 0, count: 1, query: word.into() }).unwrap() else { panic!("no answer") };
            let hits: Vec<_> = found.pages[0].hits.iter().map(|h| h.boxes[0].map(|v| f64::from(v) / high * 900.0)).collect();
            println!("{word}: {hits:?}, its line at {}", place(n));
            assert!(hits.len() == 1 && hits[0][1] < place(n) as f64 && hits[0][3] > place(n) as f64 - 20.0 && hits[0][3] < place(n) as f64 + 20.0, "{word}, {w} pixels");
        }
    }
}
