//! OCR in a PDF with the real engine and the real Tesseract (`#[ignore]`): the four things Piero asked
//! for on 1/1/2027. The pages are made here, every word in them made up: written by PDFium, drawn, and
//! put as a picture in another PDF, as a scanner does.

use super::super::ocr::OcrPage;
use super::*;

/// The page of the scan, 300 × 200 points, before it was "printed".
const PRINTED: &str = "BT /F 14 Tf 30 150 Td (Quiet rivers carry small boats) Tj 0 -40 Td (Seven green lanterns glow) Tj ET";
/// The picture of a page that size, at 300 dpi.
const SIDE: u32 = 1250;

/// A PDF of a page of 300 × 200 points, turned `rotate`, with `content` in Helvetica (`/F`) and, as
/// `/I`, the picture `scan`.
fn page_of(rotate: u32, content: &str, scan: Option<&image::RgbaImage>) -> Vec<u8> {
    let (w, h, grey) = scan.map_or((1, 1, "FF".to_string()), |s| (s.width(), s.height(), s.pixels().map(|p| format!("{:02X}", p.0[1])).collect()));
    pdf_from(&[
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] /Rotate {rotate} /Resources << /Font << /F 4 0 R >> /XObject << /I 6 0 R >> >> /Contents 5 0 R >>"),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string(),
        format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()),
        format!("<< /Type /XObject /Subtype /Image /Width {w} /Height {h} /ColorSpace /DeviceGray /BitsPerComponent 8 /Filter /ASCIIHexDecode /Length {} >>\nstream\n{grey}>\nendstream", grey.len() + 1),
    ])
}

/// What Tesseract (`program`, its English in `data`) finds in `picture`, as a PDF of its text alone.
fn read(program: &Path, data: &Path, picture: &image::RgbaImage) -> Vec<u8> {
    let mut ppm = format!("P6\n{} {}\n255\n", picture.width(), picture.height()).into_bytes();
    ppm.extend(picture.pixels().flat_map(|p| [p.0[0], p.0[1], p.0[2]]));
    let mut child = Command::new(program)
        .args(["-", "-", "-l", "eng", "--dpi", "300", "-c", "tessedit_create_pdf=1", "-c", "textonly_pdf=1", "--tessdata-dir"])
        .arg(data)
        .env_remove("TESSDATA_PREFIX")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(&ppm).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success() && out.stdout.starts_with(b"%PDF"), "{}", out.status);
    out.stdout
}

/// A scan with its page number alone is read, straightened when it lies on a side or upside down: its
/// words are found where they were printed, the number once, and the page looks as it did. Read again,
/// nothing is added. A page that is written, or that an OCR has read, is left out.
#[test]
#[ignore = "needs the PDF engine 1.7 and Tesseract: EYECANSEE_PDF_ENGINE=<its program>, EYECANSEE_TESSERACT=<its program>, EYECANSEE_TESSDATA=<the folder of eng.traineddata>"]
fn pdf_engine_ocr_live() {
    let var = |name: &str| std::env::var_os(name).map(PathBuf::from);
    let (Some(program), Some(tesseract), Some(data)) = (var("EYECANSEE_PDF_ENGINE"), var("EYECANSEE_TESSERACT"), var("EYECANSEE_TESSDATA")) else {
        return crate::test_skip::skip("no EYECANSEE_PDF_ENGINE, EYECANSEE_TESSERACT or EYECANSEE_TESSDATA");
    };
    let dir = scratch("ocr-live");
    let e = real(WAIT, IDLE);
    let save = |name: &str, bytes: &[u8]| {
        let path = dir.join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    };
    let look = |pdf: &Path| e.letters(&program, pdf, 0, 1).unwrap().expect("engine 1.7").pages[0];
    // Where `word` is on the page, in points: each of its places.
    let places = |pdf: &Path, word: &str| {
        let found = e.find(&program, pdf, 0, 1, crate::pdf_text::FIND_FLAGS, word).unwrap().unwrap();
        found.pages[0].hits.iter().map(|h| h.boxes[0]).collect::<Vec<_>>()
    };
    let printed = save("printed.pdf", &page_of(0, PRINTED, None));
    assert!(look(&printed).has_text(), "a written page is left out");
    let paper = e.draw(&program, &printed, 0, SIDE).unwrap();
    let before = save("read before.pdf", &page_of(0, "q 300 0 0 200 0 0 cm /I Do Q BT 3 Tr /F 14 Tf 30 150 Td (Quiet) Tj ET", Some(&paper)));
    assert!(look(&before).has_text(), "one an OCR has read, with five letters");
    for (rotate, turn) in [(0, 0), (90, 3), (180, 2), (270, 1)] {
        let scan = save("scan.pdf", &page_of(rotate, "q 300 0 0 200 0 0 cm /I Do Q BT /F 12 Tf 140 12 Td (1234) Tj ET", Some(&paper)));
        assert!(!look(&scan).has_text(), "a page number is not its text");
        let plan = if turn == 0 { "0".to_string() } else { format!("0r{turn}") };
        let upright = save("upright.pdf", &e.rebuild(&program, &scan, 1, &plan).unwrap().unwrap().bytes);
        let picture = e.draw(&program, &upright, 0, SIDE).unwrap();
        let text = read(&tesseract, &data, &picture);
        let new = e.searchable(&program, &scan, 1, &[OcrPage { page: 0, turn, text: text.clone() }]).unwrap().expect("engine 1.7");
        let new = save("new.pdf", &new.bytes);
        assert!(e.draw(&program, &new, 0, SIDE).unwrap() == picture, "{rotate}: drawn otherwise");
        assert_eq!(places(&new, "1234").len(), 1, "{rotate}: the page number");
        for word in ["rivers", "boats", "green", "lanterns"] {
            let ([is], [was]) = (&places(&new, word)[..], &places(&printed, word)[..]) else { panic!("{rotate}: {word} not found once") };
            // Within 3 points, a hundredth of the page, from left to right; in its line from top to bottom.
            assert!((is[0] - was[0]).abs() < 3.0 && (is[2] - was[2]).abs() < 3.0 && is[1] < was[3] && was[1] < is[3], "{rotate}: {word} at {is:?}, not {was:?}");
        }
        let read_once = look(&new);
        assert!(read_once.has_text(), "{rotate}: to be read again");
        let text = read(&tesseract, &data, &e.draw(&program, &new, 0, SIDE).unwrap());
        let again = e.searchable(&program, &new, 1, &[OcrPage { page: 0, turn: 0, text }]).unwrap().unwrap();
        let again = save("again.pdf", &again.bytes);
        assert_eq!(look(&again), read_once, "{rotate}: something added");
        assert_eq!(["1234", "rivers"].map(|w| places(&again, w).len()), [1, 1], "{rotate}");
    }
    if let Some(old) = var("EYECANSEE_PDF_ENGINE_OLD") {
        let text = OcrPage { page: 0, turn: 0, text: b"%PDF".to_vec() };
        assert_eq!((e.letters(&old, &printed, 0, 1), e.searchable(&old, &printed, 1, &[text])), (Ok(None), Ok(None)));
        assert_eq!(e.count(&old, &printed), Ok(1));
    }
}
