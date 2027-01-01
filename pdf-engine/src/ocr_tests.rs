//! PDFs given the text OCR found in them (engine 1.7, `searchable` and `letters`), all made here:
//! every word in them is made up. The texts are written as Tesseract writes them (`found`); Tesseract
//! itself reads pages in EyeCanSee's `src/pdf_engine/tests/ocr_live.rs`. PDFium writes the files:
//! `EYECANSEE_PDFIUM_DIR`, as in `rewrite_tests`.

use std::io::Write;
use std::path::Path;

use hayro::hayro_syntax::Pdf;

use crate::fold::Options;
use crate::letters::{Look, MOST};
use crate::locked_tests::{Encrypt, locked, three_and_one_more};
use crate::ocr::{self, Found};
use crate::pages::{Pages, Password};
use crate::protocol::{self, Answer, Code, Request};
use crate::rewrite::tests::{Everything, engine, give, rebuild, stream, texts};
use crate::tests::{pdf_of, three_pages};
use crate::{inherit, layers};

/// A word of a text: its left side and its base line, in points of its page from the bottom left, the
/// size of its letters, and its letters.
type Word<'a> = (f64, f64, f64, &'a str);

/// The content Tesseract writes for `words`, each on a line of its own.
fn content(words: &[Word]) -> String {
    let mut all = "q 500 0 0 400 0 0 cm Q\n".to_string();
    for (x, y, size, letters) in words {
        let hex: String = letters.encode_utf16().chain([32]).map(|u| format!("{u:04X}")).collect();
        all += &format!("BT\n3 Tr 1 0 0 1 {x} {y} Tm /f-0-0 {size} Tf 100 Tz [ <{hex}> ] TJ \nET\n");
    }
    all
}

/// A PDF of one page of 500 × 400 points as Tesseract's `textonly_pdf` makes, with this content.
fn text_only(content: &str) -> Vec<u8> {
    pdf_of(&[
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 500 400] /Contents 4 0 R /Resources << /ProcSet [/PDF /Text] /Font << /f-0-0 5 0 R >> >> >>".into(),
        stream("", content),
        "<< /Type /Font /Subtype /Type0 /BaseFont /GlyphLessFont /Encoding /Identity-H /DescendantFonts [6 0 R] /ToUnicode 7 0 R >>".into(),
        "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /GlyphLessFont /CIDToGIDMap /Identity /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /FontDescriptor 8 0 R /DW 500 >>".into(),
        stream("", "/CIDInit /ProcSet findresource begin 12 dict begin begincmap /CMapName /Made def /CMapType 2 def 1 begincodespacerange <0000> <FFFF> endcodespacerange 1 beginbfrange <0000> <FFFF> <0000> endbfrange endcmap end end"),
        "<< /Type /FontDescriptor /FontName /GlyphLessFont /Flags 5 /FontBBox [0 0 500 1000] /Ascent 1000 /Descent -1 /CapHeight 1000 /StemV 80 /ItalicAngle 0 >>".into(),
    ])
}

fn found(page: u32, turn: u8, words: &[Word]) -> Found {
    Found { page, turn, pdf: text_only(&content(words)) }
}

fn searchable(pages: &mut Pages, name: &str, n: u32, found: &[Found]) -> Vec<u8> {
    match pages.searchable(Path::new(name), n, found) {
        Answer::Pdf { pages, bytes, stuck: false, words: false } if pages == n => bytes,
        a => panic!("not made: {}", if let Answer::Error(c, why) = a { format!("{c:?} {why}") } else { "other pages".into() }),
    }
}

fn refused(a: Answer) -> (Code, String) {
    match a {
        Answer::Error(c, why) => (c, why),
        _ => panic!("made"),
    }
}

/// Where `word` is found on `page`, as parts of the page's width and height: left, top, right, bottom.
fn places(pages: &mut Pages, name: &str, page: u32, word: &str) -> Vec<[f64; 4]> {
    let Answer::Sizes(sizes) = pages.sizes(Path::new(name)) else { panic!("no sizes") };
    let (w, h) = sizes[page as usize];
    let options = Options { ignore_case: true, ignore_accents: false, join_hyphens: true, whole_words: false };
    let Answer::Found { pages: all, .. } = pages.find(Path::new(name), page, 1, options, word) else { panic!("not looked for") };
    all[0].hits.iter().map(|(_, _, boxes)| [boxes[0][0] / w, boxes[0][1] / h, boxes[0][2] / w, boxes[0][3] / h].map(f64::from)).collect()
}

fn look(pages: &mut Pages, name: &str, page: u32) -> Look {
    let Answer::Letters { pages, .. } = pages.letters(Path::new(name), page, 1) else { panic!("not looked at") };
    pages[0]
}

/// The page as drawn: its width, its height, its pixels.
fn drawn(pages: &mut Pages, name: &str, page: u32, side: u32) -> (usize, usize, Vec<u8>) {
    let Answer::Image { width, height, rgba, .. } = pages.render(Path::new(name), page, side, None) else { panic!("not drawn") };
    (width as usize, height as usize, rgba)
}

/// A page of these keys, its content `content` and, as `/I`, an image of 4 × 4 greys.
fn scan(keys: &str, content: &str) -> Vec<String> {
    vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
        format!("<< /Type /Page /Parent 2 0 R {keys} /Resources << /XObject << /I 5 0 R >> /Font << /F 6 0 R >> >> /Contents 4 0 R >>"),
        stream("", content),
        stream("/Type /XObject /Subtype /Image /Width 4 /Height 4 /ColorSpace /DeviceGray /BitsPerComponent 8 /Filter /ASCIIHexDecode", "00F0A0507F10E0338040C0D0206090B0>"),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into(),
    ]
}

#[test]
fn what_tesseract_writes_is_read() {
    let read = |c: &str| ocr::tests::words(c.as_bytes());
    // Three words on a line, the second wider, and one on a line going up.
    let c = "q 500 0 0 400 0 0 cm Q\nBT\n3 Tr 1 0 0 1 10 20 Tm /f-0-0 20 Tf 100 Tz [ <004100420020> ] TJ 50 0 Td 200 Tz [ <00430020> ] TJ 60 5 Td [ <0020> ] TJ \nET\nBT\n3 Tr 0 1 -1 0 100 200 Tm /f-0-0 10 Tf 100 Tz [ <00440045> ] TJ \nET\n";
    assert_eq!(read(c), Some(vec![[10.0, 20.0, 30.0, 40.0, 20.0], [60.0, 20.0, 80.0, 40.0, 20.0], [90.0, 200.0, 100.0, 210.0, 10.0]]), "a word of spaces is none");
    assert_eq!(read(""), Some(Vec::new()));
    assert_eq!(read("q 1 0 0 1 0 0 cm Q"), Some(Vec::new()));
    for seen in [
        "BT 1 0 0 1 0 0 Tm /f 20 Tf 100 Tz [ <0041> ] TJ ET",
        "BT 0 Tr /f 20 Tf [ <0041> ] TJ ET",
        "q 3 Tr Q BT /f 20 Tf [ <0041> ] TJ ET",
        "q 1 0 0 1 0 0 cm /Im1 Do Q",
        "0 0 10 10 re f",
        "1 0 0 1 0 0 cm",
        "Q",
        "q",
        "BT 3 Tr /f 20 Tf (A) Tj ET",
        "BT 3 Tr /f 20 Tf [ (A) ] TJ ET",
        "BT 3 Tr /f 20 Tf [ <004> ] TJ ET",
        "3 Tr 7",
        "BT 3 Tr [ <0041",
    ] {
        assert_eq!(read(seen), None, "{seen}");
    }
}

/// A line of `words` as Tesseract writes it: each its letters, how wide they are and how far from the
/// start of the word before.
fn line(words: &[(&str, f64, f64)]) -> String {
    let hex = |w: &str| w.encode_utf16().map(|u| format!("{u:04X}")).collect::<String>();
    let words: String = words.iter().map(|(w, wide, from)| format!("{from} 0 Td {wide} Tz [ <{}0020> ] TJ ", hex(w))).collect();
    format!("BT\n3 Tr 1 0 0 1 20 100 Tm /f-0-0 10 Tf {words}\nET\n")
}

/// The space Tesseract puts after every word goes between two Japanese or Chinese characters, and
/// by their marks; the word before reaches the next. Not by another writing, nor where there is room
/// for a letter, nor at the end of a line, nor where a word has been taken out.
#[test]
fn japanese_and_chinese_have_no_spaces() {
    let tidied = |c: &str| ocr::tests::tidied(c, '!');
    // 10 points high: letters 5 points wide, twice as much at 200. Each reaches the next (20, 9 and 10
    // points away) and a hundredth more.
    assert_eq!(tidied(&line(&[("見本", 180.0, 0.0), ("の", 300.0, 20.0), ("。", 50.0, 9.0), ("次", 200.0, 10.0)])).unwrap(),
        "BT\n3 Tr 1 0 0 1 20 100 Tm /f-0-0 10 Tf 0 0 Td 202.000 Tz [ <898B672C> ] TJ 20 0 Td 181.800 Tz [ <306E> ] TJ 9 0 Td 202.000 Tz [ <3002> ] TJ 10 0 Td 200 Tz [ <6B210020> ] TJ \nET\n");
    for (a, b) in [("本", "ア"), ("ー", "𠮷"), ("𠮷", "ん"), ("々", "、"), ("、", "ｱ"), ("们", "说")] {
        assert!(tidied(&line(&[(a, 200.0, 0.0), (b, 200.0, 12.0)])).is_some(), "{a}{b}");
    }
    // `b` a point after the end of `a`, as close as Tesseract's words are.
    let beside = |a: &str, b: &str| tidied(&line(&[(a, 200.0, 0.0), (b, 200.0, 10.0 * a.encode_utf16().count() as f64 + 1.0)]));
    for mark in "。、，．！？：；（）［］｛｝「」『』《》〈〉【】〔〕〖〗〜～・･｡｢｣､︰︵︶﹁﹂﹐".chars().map(String::from) {
        for (a, b) in [("本", &*mark), (&*mark, "本"), ("」", &*mark)] {
            assert!(beside(a, b).is_some(), "{a}{b}");
        }
        for (a, b) in [("pen", &*mark), (&*mark, "pen"), ("25", &*mark), ("한국", &*mark), (&*mark, "한국")] {
            assert_eq!(beside(a, b), None, "{a} {b}");
        }
    }
    for (a, b) in [("한국", "사람"), ("本", "한"), ("本", "pen"), ("pen", "本"), ("25", "日"), ("本", "Ａ"), ("１", "本"), ("本", ","), ("本", "\u{3000}")] {
        assert_eq!(beside(a, b), None, "{a} {b}");
    }
    assert_eq!(tidied(&line(&[("本", 200.0, 0.0), ("の", 200.0, 20.5)])), None, "room for a letter");
    assert_eq!(tidied(&(line(&[("本", 200.0, 0.0)]) + &line(&[("の", 200.0, 0.0)]))), None, "no farther along");
    assert_eq!(tidied(&line(&[("本", 200.0, 0.0), ("の", 200.0, 12.0)]).replace("12 0 Td", "12 -20 Td")), None, "another line");
    assert_eq!(tidied(&line(&[("本", 200.0, 0.0), ("!", 200.0, 10.0), ("の", 200.0, 5.0)])).unwrap().matches("0020").count(), 2, "one taken out");
    assert!(tidied(&line(&[("!", 200.0, 0.0), ("a", 200.0, 20.0)])).unwrap().contains("[ -1000 ] TJ 20 0 Td 200 Tz [ <00610020> ]"));
}

/// Piero, 1/1/2027: a word on a page number or a stamp is not written, nor one that an OCR before has
/// found; the word beside it is, and so is one under a large word across the page, or over a speck.
#[test]
fn words_on_text_already_there_are_known() {
    // "12" and "ab" in the picture, twice as large as the page: at 10 to 20 and 30 to 40 points, 10 high.
    let two = content(&[(20.0, 40.0, 20.0, "12"), (60.0, 40.0, 20.0, "ab")]);
    let on = |there: &[[f64; 4]]| ocr::tests::fall_on(&two, &[0.5, 0.0, 0.0, 0.5, 0.0, 0.0], there);
    assert_eq!(on(&[]), [false, false]);
    assert_eq!(on(&[[10.5, 20.0, 14.5, 27.0], [15.0, 20.0, 19.5, 27.0]]), [true, false], "a page number");
    assert_eq!(on(&[[30.0, 20.0, 40.0, 30.0]]), [false, true], "read before");
    assert_eq!(on(&[[0.0, 0.0, 60.0, 80.0]]), [false, false], "a letter across the page");
    assert_eq!(on(&[[10.0, 20.0, 12.0, 22.0]; 9]), [false, false], "specks");
    assert_eq!(on(&[[18.0, 20.0, 28.0, 30.0]]), [false, false], "a letter that only touches it");
}

/// `content` in a PDF Tesseract made of a blank page of 500 × 400 points, with its own font: PDFium
/// leaves kana and some han out of a text whose font is not in the file, as that of `text_only`.
fn in_tesseract_s_own(content: &str) -> Vec<u8> {
    let var = |name: &str| std::env::var_os(name).unwrap_or_else(|| panic!("{name}"));
    let mut child = std::process::Command::new(var("EYECANSEE_TESSERACT"))
        .args(["-", "-", "-l", "eng", "--dpi", "72", "-c", "tessedit_create_pdf=1", "-c", "textonly_pdf=1", "--tessdata-dir"])
        .arg(var("EYECANSEE_TESSDATA"))
        .env_remove("TESSDATA_PREFIX")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(&[b"P5\n500 400\n255\n", &[255; 500 * 400][..]].concat()).unwrap();
    let made = child.wait_with_output().unwrap().stdout;
    let pdf = Pdf::new(made.clone()).unwrap();
    let contents = inherit::pages(&pdf).unwrap()[0].1.get_ref(b"Contents").unwrap();
    layers::update(&made, &layers::trailer(&made).unwrap(), vec![(contents, stream("", content).into_bytes())])
}

/// The same through PDFium: words of any length are found, and what has spaces keeps them, whichever
/// way the page is turned, in a line written across and in one written downwards. The picture has the
/// proportions of its page, as a scan has: every word is as long on the page as in the text.
#[test]
#[ignore = "needs PDFium and Tesseract: EYECANSEE_PDFIUM_DIR=<folder of libpdfium.so>, EYECANSEE_TESSERACT=<its program>, EYECANSEE_TESSDATA=<the folder of eng.traineddata>"]
fn japanese_and_chinese_are_found() {
    let mut pages = engine();
    let across = line(&[("見本", 180.0, 0.0), ("の", 300.0, 20.0), ("猫", 210.0, 14.0), ("。", 50.0, 11.0), ("Made", 90.0, 14.0), ("up", 90.0, 22.0), ("次", 200.0, 14.0), ("한국", 200.0, 20.0), ("사람", 200.0, 25.0)]);
    // As Tesseract writes a column of Japanese: the line turned, from the top down.
    let down = across.replace("1 0 0 1 20 100 Tm", "0 -1 1 0 250 350 Tm");
    let read = [("across", in_tesseract_s_own(&across)), ("down", in_tesseract_s_own(&down))];
    for (rotate, (way, pdf)) in [0, 90, 180, 270].into_iter().flat_map(|r| read.iter().map(move |l| (r, l))) {
        // The text is of a page seen 500 points wide and 400 high.
        let (w, h) = if rotate % 180 == 0 { (500, 400) } else { (400, 500) };
        give(&mut pages, "a.pdf", &pdf_of(&scan(&format!("/MediaBox [0 0 {w} {h}] /Rotate {rotate}"), &format!("q {w} 0 0 {h} 0 0 cm /I Do Q"))));
        let text = [Found { page: 0, turn: 0, pdf: pdf.clone() }];
        let new = searchable(&mut pages, "a.pdf", 1, &text);
        give(&mut pages, "new.pdf", &new);
        assert_eq!(texts(&mut pages, "new.pdf")[0].trim(), "見本の猫。 Made up 次 한국 사람", "{rotate}, {way}");
        for word in ["見本の猫。", "本の", "の猫", "made up", "한국 사람"] {
            assert_eq!(places(&mut pages, "new.pdf", 0, word).len(), 1, "{rotate}, {way}: {word}");
        }
        let looked = look(&mut pages, "new.pdf", 0);
        let again = searchable(&mut pages, "new.pdf", 1, &text);
        give(&mut pages, "again.pdf", &again);
        assert_eq!(look(&mut pages, "again.pdf", 0), looked, "{rotate}, {way}: added something");
    }
}

#[test]
fn requests_and_answers_of_ocr() {
    let body = b"3 1 4\n%P\nF0 2 0\n";
    let mut input = [&b"letters 3 50 5\na.pdfsearchable 7 "[..], body.len().to_string().as_bytes(), b" 5\nb.pdf", body, b"searchable 7 6 5\nc.pdf1 4 0\nsearchable 7 7 5\nc.pdf1 1 9\nxsearchable 7 0 5\nd.pdfpages 5\ne.pdf"].concat();
    let mut left = &input[..];
    let mut next = || protocol::read_request(&mut left).unwrap();
    assert_eq!(next(), Ok(Request::Letters { path: "a.pdf".into(), first: 3, count: 50 }));
    let found = vec![Found { page: 3, turn: 1, pdf: b"%P\nF".to_vec() }, Found { page: 0, turn: 2, pdf: Vec::new() }];
    assert_eq!(next(), Ok(Request::Searchable { path: "b.pdf".into(), pages: 7, found }));
    assert_eq!(next(), Err("bad text of the pages".into()), "no such turn");
    assert_eq!(next(), Err("bad text of the pages".into()), "longer than there is");
    assert_eq!(next(), Ok(Request::Searchable { path: "d.pdf".into(), pages: 7, found: Vec::new() }));
    assert_eq!(next(), Ok(Request::Pages("e.pdf".into())), "what is wrong is read past");
    // Bytes that are not there, or too many: nothing after them can be a request.
    input = b"searchable 7 9 5\na.pdfabc".to_vec();
    assert_eq!(protocol::read_request(&mut &input[..]), None);
    for head in [format!("searchable 7 {} 5\n", protocol::MAX_FOUND + 1), format!("searchable 7 0 {}\n", protocol::MAX_PATH + 1), "searchable 7 x 5\n".into(), "searchable 7 5\n".into()] {
        assert_eq!(protocol::read_request(&mut format!("{head}a.pdfpages 5\na.pdf").as_bytes()), None, "{head}");
    }
    let mut out = Vec::new();
    protocol::write_answer(&mut out, &Answer::Letters { pages: vec![Look { letters: 12, hidden: 3, images: 98 }, Look::default()], total: 9 }).unwrap();
    assert_eq!(out, b"letters 2 9\n12 3 98\n0 0 0\n");
    assert_eq!(crate::limit(&Ok(Request::Searchable { path: "a".into(), pages: 1, found: Vec::new() })).as_secs(), 120);
}

/// Without PDFium nothing is written, and a file that is not what EyeCanSee thinks is not touched.
#[test]
fn only_pdfium_writes_the_text() {
    let mut pages = Pages::new(None);
    pages.speak(4);
    give(&mut pages, "a.pdf", &three_pages());
    let mut ask = |name: &str, n, f: &[Found]| refused(pages.searchable(Path::new(name), n, f)).0;
    assert_eq!(ask("a.pdf", 3, &[found(0, 0, &[(10.0, 10.0, 10.0, "ALPHA")])]), Code::Write);
    assert_eq!(ask("a.pdf", 4, &[]), Code::Page);
    assert_eq!(ask("a.pdf", 3, &[found(3, 0, &[])]), Code::Page);
    assert_eq!(ask("a.pdf", 3, &[found(1, 0, &[]), found(1, 1, &[])]), Code::Request);
    assert_eq!(ask("b.pdf", 3, &[]), Code::Absent);
    assert_eq!(pages.letters(Path::new("a.pdf"), 1, 9), Answer::Letters { pages: vec![Look::default(); 2], total: 3 });
}

/// The text goes where it was read whatever the page is: turned in the four ways, turned again to be
/// upright, its box cut, or not from 0,0, or in units of its own, and with a content that leaves a
/// matrix and a clip open. And the page is drawn as it was.
#[test]
#[ignore = "needs PDFium: EYECANSEE_PDFIUM_DIR=<folder of libpdfium.so>"]
fn the_text_is_where_it_was_read() {
    let mut pages = engine();
    let boxes = [
        "/MediaBox [0 0 300 200]",
        "/MediaBox [-50 1000 250 1200]",
        "/MediaBox [0 0 600 500] /CropBox [100 150 400 350]",
        "/MediaBox [0 0 300 200] /CropBox [50 -40 900 120]",
        "/MediaBox [0 0 300 200] /UserUnit 2.5",
    ];
    // Left open: two `q`, a matrix, a clip, a colour; or one `Q` too many.
    let contents = ["q 300 0 0 200 0 0 cm /I Do Q", "q q 300 0 0 200 0 0 cm /I Do 0.01 0 0 0.02 3 4 cm 0 0 1 1 re W n 1 0 0 rg", "q 600 0 0 500 0 0 cm /I Do Q Q Q 3 0 0 3 9 9 cm"];
    // In the picture of 500 × 400: a tenth from the left, an eighth up; and near the other corner.
    let words: [Word; 2] = [(50.0, 50.0, 20.0, "Alpha"), (350.0, 340.0, 40.0, "Bravo")];
    let at = [[0.1, 0.825, 0.2, 0.875], [0.7, 0.05, 0.9, 0.15]];
    let mut worst: f64 = 0.0;
    for keys in boxes {
        for content in contents {
            for rotate in [0, 90, 180, 270] {
                let file = pdf_of(&scan(&format!("{keys} /Rotate {rotate}"), content));
                give(&mut pages, "a.pdf", &file);
                let before = drawn(&mut pages, "a.pdf", 0, 400);
                for turn in 0..4 {
                    let what = format!("{keys}, {rotate}, {turn} more, {content}");
                    let new = searchable(&mut pages, "a.pdf", 1, &[found(0, turn, &words)]);
                    give(&mut pages, "new.pdf", &new);
                    let now = drawn(&mut pages, "new.pdf", 0, 400);
                    if turn == 0 {
                        assert!(now == before, "{what}: drawn otherwise");
                    } else {
                        let Answer::Pdf { bytes, .. } = rebuild(&mut pages, "a.pdf", 1, &format!("0r{turn}")) else { panic!("{what}") };
                        give(&mut pages, "turned.pdf", &bytes);
                        assert!(now == drawn(&mut pages, "turned.pdf", 0, 400), "{what}: not as the page turned alone");
                    }
                    for ((.., word), at) in words.iter().zip(at) {
                        let [is] = places(&mut pages, "new.pdf", 0, word)[..] else { panic!("{what}: {word} not found once") };
                        // The font made here has no height of its own (Tesseract's has): its top is lower.
                        let off = [is[0] - at[0], (is[1] - at[1] - 0.04).clamp(0.0, is[1] - at[1]), is[2] - at[2], is[3] - at[3]];
                        worst = off.iter().fold(worst, |w, o| w.max(o.abs()));
                        assert!(worst < 0.01, "{what}: {word} at {is:?}, not {at:?}");
                    }
                }
            }
        }
    }
    eprintln!("the farthest a side of a word is from its place: {worst:.4} of the page");
}

/// Pages with what pages have: shared resources and those of their group, a list of contents, none
/// at all, the same page twice; only the pages named are changed, the font is there once, and every
/// stream of the original is in the new file, byte for byte.
#[test]
#[ignore = "needs PDFium: EYECANSEE_PDFIUM_DIR=<folder of libpdfium.so>"]
fn the_rest_of_the_file_stays() {
    let mut pages = engine();
    let image = "00F0A0507F10E0338040C0D0206090B0>";
    let file = pdf_of(&[
        "<< /Type /Catalog /Pages 2 0 R /Outlines 14 0 R /Metadata 16 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 6 /MediaBox [0 0 300 200] >>".into(),
        "<< /Type /Pages /Parent 2 0 R /Kids [5 0 R 6 0 R] /Count 2 /Resources 9 0 R /Rotate 90 >>".into(),
        "<< /Type /Pages /Parent 2 0 R /Kids [7 0 R 8 0 R 7 0 R 17 0 R] /Count 4 >>".into(),
        "<< /Type /Page /Parent 3 0 R /Contents 10 0 R >>".into(),
        "<< /Type /Page /Parent 3 0 R /Contents [10 0 R 11 0 R] >>".into(),
        "<< /Type /Page /Parent 4 0 R /Resources 9 0 R /Contents 12 0 R /Annots [<< /Type /Annot /Subtype /Text /Rect [5 5 20 20] /Contents (Made note) >>] >>".into(),
        "<< /Type /Page /Parent 4 0 R >>".into(),
        "<< /XObject 15 0 R /Font << /F << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> >> >>".into(),
        stream("", "q 300 0 0 200 0 0 cm /I Do Q"),
        stream("", "0 1 0 rg 0 0 40 40 re f"),
        "[10 0 R 11 0 R]".into(),
        stream("/Type /XObject /Subtype /Image /Width 4 /Height 4 /ColorSpace /DeviceGray /BitsPerComponent 8 /Filter /ASCIIHexDecode", image),
        "<< /Type /Outlines /First 18 0 R /Last 18 0 R /Count 1 >>".into(),
        "<< /I 13 0 R >>".into(),
        stream("/Type /Metadata /Subtype /XML", "<?xpacket begin='' id='x'?><x:xmpmeta xmlns:x='adobe:ns:meta/'>XMP WORDS</x:xmpmeta><?xpacket end='w'?>"),
        "<< /Type /Page /Parent 4 0 R /Resources 9 0 R /Contents 10 0 R >>".into(),
        "<< /Title (Made mark) /Parent 14 0 R /Dest [17 0 R /Fit] >>".into(),
    ]);
    give(&mut pages, "a.pdf", &file);
    let before: Vec<_> = (0..6).map(|p| drawn(&mut pages, "a.pdf", p, 300)).collect();
    let text = |p, word| found(p, 0, &[(50.0, 50.0, 20.0, word)]);
    let all = [text(0, "Alpha"), text(1, "Bravo"), text(2, "Charlie"), text(3, "Delta"), text(4, "Echo")];
    let new = searchable(&mut pages, "a.pdf", 6, &all);
    give(&mut pages, "new.pdf", &new);
    // The third page and the fifth are one: the first text alone.
    assert_eq!(texts(&mut pages, "new.pdf").iter().map(|t| t.trim()).collect::<Vec<_>>(), ["Alpha", "Bravo", "Charlie", "Delta", "Charlie", ""]);
    assert!((0..6).map(|p| drawn(&mut pages, "new.pdf", p, 300)).eq(before), "drawn otherwise");
    let count = |what: &[u8]| new.windows(what.len()).filter(|w| *w == what).count();
    assert_eq!((count(b"/DescendantFonts"), count(b"/ToUnicode"), count(image.as_bytes())), (1, 1, 1));
    assert_eq!(count(b"/Subtype/Form") + count(b"/Subtype /Form"), 4);
    let all = Everything::of(&new);
    assert_eq!(all.unlisted, 0);
    for w in ["Made note", "Made mark", "XMP WORDS", "0 1 0 rg 0 0 40 40 re f"] {
        assert!(all.has(w), "{w}");
    }
    let hex = |s: &str| s.bytes().map(|b| format!("00{b:02X}")).collect::<String>();
    let has = |bytes: &[u8], w: &str| Everything::of(bytes).has(&hex(w));
    assert!(has(&new, "Bravo") && !has(&new, "Echo"));
    // hayro lists once a page listed twice (five here, PDFium six): the new file is to it as the original.
    let listed = |bytes: &[u8]| Pdf::new(bytes.to_vec()).unwrap().pages().len();
    assert_eq!((listed(&file), listed(&new)), (5, 5));
    // A page taken out later takes its text with it.
    let Answer::Pdf { bytes, .. } = rebuild(&mut pages, "new.pdf", 6, "0 2-5") else { panic!() };
    assert!(has(&bytes, "Alpha") && !has(&bytes, "Bravo"));
}

/// A page the file lists twice, to be turned in both its places, turns once, with its text where it
/// was read; it cannot be turned in two ways.
#[test]
#[ignore = "needs PDFium: EYECANSEE_PDFIUM_DIR=<folder of libpdfium.so>"]
fn a_page_listed_twice_turns_once_with_its_text() {
    let mut pages = engine();
    let mut file = scan("/MediaBox [0 0 300 200]", "q 300 0 0 200 0 0 cm /I Do Q");
    file[1] = "<< /Type /Pages /Kids [3 0 R 3 0 R] /Count 2 >>".into();
    give(&mut pages, "a.pdf", &pdf_of(&file));
    let text = |page, turn| found(page, turn, &[(50.0, 50.0, 20.0, "Alpha")]);
    let new = searchable(&mut pages, "a.pdf", 2, &[text(0, 1), text(1, 1)]);
    give(&mut pages, "new.pdf", &new);
    assert_eq!(pages.sizes(Path::new("new.pdf")), Answer::Sizes(vec![(200.0, 300.0); 2]));
    for page in [0, 1] {
        let [at] = places(&mut pages, "new.pdf", page, "Alpha")[..] else { panic!("not found once on {page}") };
        assert!((at[0] - 0.1).abs() < 0.01 && (at[2] - 0.2).abs() < 0.01 && (at[3] - 0.875).abs() < 0.01, "{at:?}");
    }
    assert_eq!(refused(pages.searchable(Path::new("a.pdf"), 2, &[text(0, 1), text(1, 2)])).0, Code::Write);
}

/// Encrypted files stay so, with their passwords, wherever their /Encrypt is; what one page shares
/// with others, when it has texts another key reads, is refused.
#[test]
#[ignore = "needs PDFium: EYECANSEE_PDFIUM_DIR=<folder of libpdfium.so>"]
fn an_encrypted_file_is_given_text() {
    let mut pages = engine();
    let text = |p, turn, word| found(p, turn, &[(50.0, 50.0, 20.0, word)]);
    for (packed, at) in [(false, Encrypt::Inside), (false, Encrypt::Apart), (true, Encrypt::Inside), (true, Encrypt::Apart)] {
        give(&mut pages, "a.pdf", &locked(&three_and_one_more(), packed, at));
        let new = searchable(&mut pages, "a.pdf", 3, &[text(0, 0, "Delta"), text(2, 1, "Echo")]);
        give(&mut pages, "new.pdf", &new);
        let t = texts(&mut pages, "new.pdf");
        assert!(t[0].contains("ALPHA") && t[0].contains("Delta") && t[1] == "BRAVO" && t[2].contains("CHARLIE") && t[2].contains("Echo"), "{packed}, {at:?}: {t:?}");
        assert!(new.windows(8).any(|w| w == b"/Encrypt"), "encrypted still");
        assert!(!new.windows(20).any(|w| w == b"00440065006C00740061"), "its text is not encrypted");
    }
    let mut shared = three_and_one_more();
    for page in &mut shared[2..5] {
        *page = page.replace("/Resources << /Font << /F 9 0 R >> >>", "/Resources 10 0 R");
    }
    shared[9] = "<< /Font << /F 9 0 R >> /ColorSpace << /C [/Indexed /DeviceGray 1 (ab)] >> >>".into();
    give(&mut pages, "a.pdf", &locked(&shared, false, Encrypt::Apart));
    let (code, why) = refused(pages.searchable(Path::new("a.pdf"), 3, &[text(0, 0, "Delta")]));
    assert!(code == Code::Write && why.starts_with("encrypted"), "{why}");
    give(&mut pages, "a.pdf", &pdf_of(&shared));
    searchable(&mut pages, "a.pdf", 3, &[text(0, 0, "Delta")]);
    // AES-256, with a password.
    let pw = |s: &str| Password(s.to_string());
    give(&mut pages, "r6.pdf", include_bytes!("fixtures/locked-r6.pdf"));
    assert_eq!(refused(pages.searchable(Path::new("r6.pdf"), 2, &[text(0, 0, "Delta")])).0, Code::Password);
    assert_eq!(pages.unlock(Path::new("r6.pdf"), &pw("pässwörd€")), Answer::Pages(2));
    let new = searchable(&mut pages, "r6.pdf", 2, &[text(0, 0, "Delta"), text(1, 2, "Echo")]);
    give(&mut pages, "new6.pdf", &new);
    assert!(matches!(pages.count(Path::new("new6.pdf")), Answer::Error(Code::Password, _)));
    for by in ["pässwörd€", "owner"] {
        assert_eq!(pages.unlock(Path::new("new6.pdf"), &pw(by)), Answer::Pages(2));
        let t = texts(&mut pages, "new6.pdf");
        assert!(t[0].contains("Delta") && t[0].contains("Hello world") && t[1].contains("Echo"), "{t:?}");
        assert_eq!(pages.permissions(Path::new("new6.pdf")), Answer::Permissions { print: false, copy: false });
    }
}

/// A file whose end is broken is given its text too; a text that is not Tesseract's is refused.
#[test]
#[ignore = "needs PDFium: EYECANSEE_PDFIUM_DIR=<folder of libpdfium.so>"]
fn odd_files_and_odd_texts() {
    let mut pages = engine();
    let good = pdf_of(&scan("/MediaBox [0 0 300 200]", "q 300 0 0 200 0 0 cm /I Do Q"));
    let end = good.windows(9).rposition(|w| w == b"startxref").unwrap();
    give(&mut pages, "a.pdf", &[&good[..end], b"startxref\n5\n%%EOF\n"].concat());
    let new = searchable(&mut pages, "a.pdf", 1, &[found(0, 0, &[(50.0, 50.0, 20.0, "Alpha")])]);
    give(&mut pages, "new.pdf", &new);
    assert_eq!(texts(&mut pages, "new.pdf")[0].trim(), "Alpha");
    give(&mut pages, "a.pdf", &good);
    for (pdf, what) in [(b"not a PDF".to_vec(), "junk"), (three_pages(), "three pages"), (text_only("0 0 10 10 re f"), "a square"), (good.clone(), "an image")] {
        let (code, why) = refused(pages.searchable(Path::new("a.pdf"), 1, &[Found { page: 0, turn: 0, pdf }]));
        assert!(code == Code::Write && why.starts_with("page 0: "), "{what}: {why}");
    }
    // The shapes of a Type 3 font are seen however they are drawn.
    let other = |from: &str, to: &str| String::from_utf8(text_only(&content(&[(50.0, 50.0, 20.0, "Alpha")]))).unwrap().replace(from, to).into_bytes();
    let (code, why) = refused(pages.searchable(Path::new("a.pdf"), 1, &[Found { page: 0, turn: 0, pdf: other("/Subtype /Type0", "/Subtype /Type3") }]));
    assert!(code == Code::Write && why.ends_with("is seen"), "{why}");
    // All the texts have one font, called in one way.
    give(&mut pages, "three.pdf", &three_pages());
    let two = [Found { page: 0, turn: 0, pdf: other("", "") }, Found { page: 1, turn: 0, pdf: other("f-0-0", "g-0-0") }];
    let (code, why) = refused(pages.searchable(Path::new("three.pdf"), 3, &two));
    assert!(code == Code::Write && why.contains("same font"), "{why}");
    // A word without a width is no text already there.
    let flat = Found { page: 0, turn: 0, pdf: text_only("BT 3 Tr 1 0 0 1 50 50 Tm /f-0-0 20 Tf 0 Tz [ <00410042> ] TJ ET") };
    give(&mut pages, "number.pdf", &pdf_of(&scan("/MediaBox [0 0 300 200]", "BT /F 10 Tf 250 180 Td (7) Tj ET")));
    let new = searchable(&mut pages, "number.pdf", 1, &[flat]);
    assert!(Everything::of(&new).has("<00410042>"));
    // No words, or no text at all: the page is only turned.
    for f in [found(0, 1, &[]), Found { page: 0, turn: 1, pdf: Vec::new() }] {
        let new = searchable(&mut pages, "a.pdf", 1, &[f]);
        give(&mut pages, "new.pdf", &new);
        assert_eq!(pages.sizes(Path::new("new.pdf")), Answer::Sizes(vec![(200.0, 300.0)]));
        assert_eq!(look(&mut pages, "new.pdf", 0), Look { letters: 0, hidden: 0, images: 100 });
    }
}

/// What `letters` says of a scan, of one with its number alone, of a written page, of one another OCR
/// has read (with few letters too), of a scan in strips and in a form, and of a picture in a corner.
#[test]
#[ignore = "needs PDFium: EYECANSEE_PDFIUM_DIR=<folder of libpdfium.so>"]
fn what_a_page_has_is_said() {
    let mut pages = engine();
    let whole = "q 300 0 0 200 0 0 cm /I Do Q ";
    let mut of = |content: &str| {
        give(&mut pages, "a.pdf", &pdf_of(&scan("/MediaBox [0 0 300 200] /Rotate 90", content)));
        let l = look(&mut pages, "a.pdf", 0);
        (l.letters, l.hidden, l.images)
    };
    assert_eq!(of(whole), (0, 0, 100));
    assert_eq!(of(&format!("{whole} BT /F 10 Tf 140 10 Td (- 12 -) Tj ET")), (2, 0, 100));
    assert_eq!(of(&format!("{whole} BT 3 Tr /F 10 Tf 140 10 Td (Read before) Tj ET")), (10, 10, 100));
    assert_eq!(of("BT /F 10 Tf 20 100 Td (Chapter one) Tj ET"), (10, 0, 0));
    let lines: String = (0..10).map(|i| format!("BT /F 2 Tf 1 {} Td ({}) Tj ET ", 100 + 5 * i, "made up ".repeat(20))).collect();
    assert_eq!(of(&lines), (MOST, 0, 0), "stops there");
    assert_eq!(of("q 300 0 0 50 0 0 cm /I Do Q q 300 0 0 50 0 50 cm /I Do Q q 300 0 0 50 0 100 cm /I Do Q"), (0, 0, 75));
    assert_eq!(of("q 60 0 0 50 -10 170 cm /I Do Q").2, 2, "what is out of the page is not counted");
    let mut form = scan("/MediaBox [0 0 300 200]", "q 2 0 0 2 0 0 cm /I Do Q");
    form.push(form[4].clone());
    form[4] = stream("/Type /XObject /Subtype /Form /BBox [0 0 150 100] /Matrix [1 0 0 1 0 50] /Resources << /XObject << /J 7 0 R >> >>", "q 150 0 0 50 0 0 cm /J Do Q");
    give(&mut pages, "form.pdf", &pdf_of(&form));
    assert_eq!(look(&mut pages, "form.pdf", 0).images, 50);
}

/// Piero, 1/1/2027: no word twice. Words that fall on text the page has (its number, a stamp) are not
/// written, those beside it are, and so are those under a large word written across the scan; the
/// same text given twice adds nothing.
#[test]
#[ignore = "needs PDFium: EYECANSEE_PDFIUM_DIR=<folder of libpdfium.so>"]
fn a_word_already_there_is_not_written_again() {
    let mut pages = engine();
    for rotate in [0, 90, 180, 270] {
        // A page of 300 × 200 as it is seen turned: its number, real text, upright for who looks.
        let (keys, turned) = match rotate {
            0 => ("/MediaBox [0 0 300 200]", "1 0 0 1 0 0"),
            90 => ("/MediaBox [0 0 200 300]", "0 1 -1 0 200 0"),
            180 => ("/MediaBox [0 0 300 200]", "-1 0 0 -1 300 200"),
            _ => ("/MediaBox [0 0 200 300]", "0 -1 1 0 0 300"),
        };
        let content = format!("q 300 0 0 300 0 0 cm /I Do Q q {turned} cm BT /F 10 Tf 150 20 Td (1234) Tj ET BT /F 90 Tf 10 60 Td (COPY) Tj ET Q");
        give(&mut pages, "a.pdf", &pdf_of(&scan(&format!("{keys} /Rotate {rotate}"), &content)));
        // The picture is 500 × 400: 5/3 and 2 times larger.
        let words: &[Word] = &[(250.0, 40.0, 20.0, "1234"), (310.0, 40.0, 20.0, "beside"), (60.0, 160.0, 20.0, "below")];
        let new = searchable(&mut pages, "a.pdf", 1, &[found(0, 0, words)]);
        give(&mut pages, "new.pdf", &new);
        for word in ["1234", "beside", "below", "copy"] {
            assert_eq!(places(&mut pages, "new.pdf", 0, word).len(), 1, "{rotate}: {word}");
        }
        let looked = look(&mut pages, "new.pdf", 0);
        assert_eq!((looked.letters, looked.hidden), (19, 11), "{rotate}");
        let again = searchable(&mut pages, "new.pdf", 1, &[found(0, 0, words)]);
        give(&mut pages, "again.pdf", &again);
        assert_eq!(look(&mut pages, "again.pdf", 0), looked, "{rotate}: added something");
        // Other words on the same page: a form more.
        let more = searchable(&mut pages, "new.pdf", 1, &[found(0, 0, &[(20.0, 360.0, 20.0, "above")])]);
        give(&mut pages, "more.pdf", &more);
        assert_eq!(["above", "beside"].map(|w| places(&mut pages, "more.pdf", 0, w).len()), [1, 1]);
    }
}
