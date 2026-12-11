//! The text through PDFium (engine 1.2), on PDFs with text made here and, when given, on the files
//! of the `test-files` collection. `#[ignore]`: they need PDFium (`EYECANSEE_PDFIUM_DIR`, as
//! `pdfium_draws_the_pages`); the collection's tests also `EYECANSEE_TEST_FILES` (the folder
//! `test-files`, never copied into the repository).

use super::*;
use crate::fold::{CONTINUED, GENERATED, HYPHEN, Options};
use crate::protocol::CharBox;

const ALL: Options = Options { ignore_case: true, ignore_accents: true, join_hyphens: true, whole_words: false };

/// A page with text: its /MediaBox, its /Rotate and lines `(x, y, text)` in Helvetica of 20
/// points, at those places of the page's own space.
struct TextPage<'a>([f32; 4], u32, &'a [(f32, f32, &'a str)]);

fn text_pdf(pages: &[TextPage]) -> Vec<u8> {
    let n = pages.len();
    let kids: Vec<String> = (0..n).map(|i| format!("{} 0 R", 4 + 2 * i)).collect();
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        format!("<< /Type /Pages /Kids [{}] /Count {n} >>", kids.join(" ")),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".to_string(),
    ];
    for (i, TextPage([x0, y0, x1, y1], rotate, lines)) in pages.iter().enumerate() {
        objects.push(format!("<< /Type /Page /Parent 2 0 R /MediaBox [{x0} {y0} {x1} {y1}] /Rotate {rotate} /Resources << /Font << /F1 3 0 R >> >> /Contents {} 0 R >>", 5 + 2 * i));
        let content: String = lines.iter().map(|(x, y, t)| format!("BT /F1 20 Tf {x} {y} Td ({t}) Tj ET\n")).collect();
        objects.push(format!("<< /Length {} >>\nstream\n{content}endstream", content.len()));
    }
    let mut pdf = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (i, o) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        pdf.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
    }
    let xref = pdf.len();
    pdf.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes());
    for o in offsets {
        pdf.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    pdf.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objects.len() + 1).as_bytes());
    pdf
}

fn pdfium() -> Pages {
    let lib = std::env::var_os("EYECANSEE_PDFIUM_DIR").expect("EYECANSEE_PDFIUM_DIR");
    let pages = Pages::new(Some(Path::new(&lib)));
    assert!(pages.has_pdfium());
    pages
}

fn chars(pages: &mut Pages, pdf: &Path, page: u32) -> (bool, (f32, f32), Vec<CharBox>) {
    match pages.chars(pdf, page) {
        Answer::Chars { copy, size, chars } => (copy, size, chars),
        a => panic!("{a:?}"),
    }
}

fn string(chars: &[CharBox]) -> String {
    chars.iter().map(|c| char::from_u32(c.ch.code()).unwrap()).collect()
}

/// The box of the first character `c` of the page.
fn box_of(chars: &[CharBox], c: char) -> [f32; 4] {
    chars.iter().find(|b| b.ch.code() == c as u32).unwrap_or_else(|| panic!("no {c:?} in {:?}", string(chars))).bounds
}

fn inside(b: [f32; 4], (w, h): (f32, f32)) -> bool {
    b[0] >= -0.5 && b[1] >= -0.5 && b[2] <= w + 0.5 && b[3] <= h + 0.5 && b[0] <= b[2] && b[1] <= b[3]
}

/// The same line on three pages: upright, turned by /Rotate 90, and with a /MediaBox that does
/// not start at 0,0. The boxes are where the page is drawn, as `sizes` measures it.
#[test]
#[ignore = "needs PDFium: EYECANSEE_PDFIUM_DIR=<folder of libpdfium.so>"]
fn boxes_are_in_the_page_as_drawn() {
    let dir = Dir::new("text-boxes");
    let mut pages = pdfium();
    let line: &[(f32, f32, &str)] = &[(100.0, 700.0, "Hello world")];
    let moved: &[(f32, f32, &str)] = &[(1100.0, 2700.0, "Hello world")];
    let pdf = dir.file("boxes.pdf", &text_pdf(&[TextPage([0.0, 0.0, 600.0, 800.0], 0, line), TextPage([0.0, 0.0, 600.0, 800.0], 90, line), TextPage([1000.0, 2000.0, 1600.0, 2800.0], 0, moved)]));
    let (copy, size, upright) = chars(&mut pages, &pdf, 0);
    assert!(copy);
    assert_eq!(size, (600.0, 800.0));
    assert_eq!(string(&upright), "Hello world");
    // «H» starts at x 100; its line holds the base line, 100 points from the top.
    let h = box_of(&upright, 'H');
    assert!((h[0] - 100.0).abs() < 1.5 && h[1] < 100.0 && h[3] > 100.0 && h[1] > 70.0, "{h:?}");
    assert!(box_of(&upright, 'w')[0] > h[2], "left to right");
    // Turned a quarter clockwise: the page drawn is 800 × 600 and the line goes down from (700, 100).
    let (_, size, turned) = chars(&mut pages, &pdf, 1);
    assert_eq!(size, (800.0, 600.0));
    let t = box_of(&turned, 'H');
    assert!((t[1] - 100.0).abs() < 1.5 && t[0] < 701.0 && t[2] > 710.0 && t[2] < 730.0, "{t:?}");
    assert!(box_of(&turned, 'w')[1] > t[3], "top to bottom");
    // The page whose box starts at 1000,2000 is drawn as the first.
    let (_, size, moved) = chars(&mut pages, &pdf, 2);
    assert_eq!(size, (600.0, 800.0));
    for (a, b) in upright.iter().zip(&moved) {
        assert!(a.bounds.iter().zip(b.bounds).all(|(x, y)| (x - y).abs() < 0.05), "{a:?} {b:?}");
    }
    for (c, s) in [(&upright, (600.0, 800.0)), (&turned, (800.0, 600.0)), (&moved, (600.0, 800.0))] {
        assert!(c.iter().all(|b| inside(b.bounds, s)), "{c:?}");
    }
    assert!(matches!(pages.chars(&pdf, 3), Answer::Error(Code::Page, _)));
}

/// A word broken at the end of a line, a page with no text, and the text and search of several
/// pages.
#[test]
#[ignore = "needs PDFium: EYECANSEE_PDFIUM_DIR=<folder of libpdfium.so>"]
fn text_and_search_through_pdfium() {
    let dir = Dir::new("text-find");
    let mut pages = pdfium();
    let first: &[(f32, f32, &str)] = &[(72.0, 700.0, "La cooperazione inter-"), (72.0, 676.0, "nazionale \\350 Perch\\351 no"), (72.0, 652.0, "fine")];
    let second: &[(f32, f32, &str)] = &[(72.0, 700.0, "PERCHE la cooperazione")];
    let pdf = dir.file("words.pdf", &text_pdf(&[TextPage([0.0, 0.0, 600.0, 800.0], 0, first), TextPage([0.0, 0.0, 600.0, 800.0], 0, &[]), TextPage([0.0, 0.0, 600.0, 800.0], 0, second)]));
    let (_, _, c) = chars(&mut pages, &pdf, 0);
    let hyphen: Vec<_> = c.iter().filter(|b| b.ch.flags() & HYPHEN != 0).collect();
    assert_eq!(hyphen.len(), 1, "PDFium marks the hyphen: {:?}", string(&c));
    assert!(c.iter().any(|b| b.ch.flags() & GENERATED != 0 && b.ch.code() == 10), "PDFium's line end: {:?}", string(&c));
    let Answer::Text { copy: true, pages: text } = pages.text(&pdf, (0, 0), (2, u32::MAX)) else { panic!() };
    assert_eq!(text, [(0, "La cooperazione internazionale è Perché no\nfine".to_string()), (1, String::new()), (2, "PERCHE la cooperazione".to_string())]);
    // The first word on, up to «coop» of the last page.
    let Answer::Text { pages: part, .. } = pages.text(&pdf, (0, 3), (2, 14)) else { panic!() };
    assert_eq!(part.iter().map(|p| p.1.as_str()).collect::<Vec<_>>(), ["cooperazione internazionale è Perché no\nfine", "", "PERCHE la coop"]);
    let Answer::Found { pages: found, total: 3 } = pages.find(&pdf, 0, 9, ALL, "internazionale") else { panic!() };
    assert_eq!(found.iter().map(|p| (p.page, p.hits.len())).collect::<Vec<_>>(), [(0, 1), (1, 0), (2, 0)]);
    assert_eq!(found[1].chars, 0, "no text on the empty page");
    // On two lines: two boxes, one above the other.
    let (first_char, count, boxes) = &found[0].hits[0];
    assert_eq!(text_of(&c, *first_char, *count), "inter\u{2}nazionale");
    assert_eq!(boxes.len(), 2, "{boxes:?}");
    assert!(boxes[0][3] <= boxes[1][1] + 1.0 && boxes.iter().all(|b| inside(*b, (600.0, 800.0))), "{boxes:?}");
    let Answer::Found { pages: found, .. } = pages.find(&pdf, 0, 9, ALL, "perche") else { panic!() };
    assert_eq!(found.iter().map(|p| p.hits.len()).sum::<usize>(), 2);
    let Answer::Found { pages: found, .. } = pages.find(&pdf, 0, 9, Options::default(), "Perche") else { panic!() };
    assert_eq!(found.iter().map(|p| p.hits.len()).sum::<usize>(), 0, "accents and case counted");
    let Answer::Found { pages: found, .. } = pages.find(&pdf, 0, 9, Options { join_hyphens: false, ..ALL }, "internazionale") else { panic!() };
    assert_eq!(found.iter().map(|p| p.hits.len()).sum::<usize>(), 0, "the hyphen as a hyphen");
    // From page 2 on, and past the end.
    let Answer::Found { pages: found, .. } = pages.find(&pdf, 2, 9, ALL, "cooperazione") else { panic!() };
    assert_eq!(found.iter().map(|p| (p.page, p.hits.len())).collect::<Vec<_>>(), [(2, 1)]);
    assert_eq!(pages.find(&pdf, 5, 9, ALL, "x"), Answer::Found { pages: Vec::new(), total: 3 });
}

fn text_of(c: &[CharBox], first: u32, count: u32) -> String {
    string(&c[first as usize..(first + count) as usize])
}

/// The collection's folder, or nothing (the test says so and passes).
fn collection() -> Option<PathBuf> {
    let d = std::env::var_os("EYECANSEE_TEST_FILES").map(PathBuf::from);
    if d.is_none() {
        eprintln!("EYECANSEE_TEST_FILES not given: nothing to try");
    }
    d
}

/// Copying forbidden by the owner (`enc-owner-only.pdf`: no password to open, copy not allowed,
/// `pdf/FONTI.md` of the collection) and allowed on a file not encrypted.
#[test]
#[ignore = "needs PDFium and the collection: EYECANSEE_PDFIUM_DIR, EYECANSEE_TEST_FILES"]
fn copy_forbidden_by_the_owner() {
    let Some(files) = collection() else { return };
    let mut pages = pdfium();
    let owner = files.join("pdf/enc-owner-only.pdf");
    let (copy, _, c) = chars(&mut pages, &owner, 0);
    assert!(!copy, "the owner forbids copying");
    assert!(!c.is_empty(), "the text is there, for searching");
    assert!(matches!(pages.text(&owner, (0, 0), (0, u32::MAX)), Answer::Text { copy: false, .. }));
    let (copy, ..) = chars(&mut pages, &files.join("pdf/rotate-mix.pdf"), 0);
    assert!(copy);
    // pdfium-render's own answer is the wrong one (bit 10 for revisions 3 and 4).
    let lib = pages.pdfium.unwrap();
    let doc = lib.load_pdf_from_file(&owner, None).unwrap();
    assert_eq!(doc.permissions().can_extract_text_and_graphics().ok(), Some(true), "pdfium-render changed: read again");
    assert!(!text::copy_allowed(lib, &doc, &owner, None));
}

/// AES-256 with only the owner's password, R6 and R5 (`enc-aes256-r*-owner-*.pdf`, made by the
/// collection's `pdf/genera_pdf.py`): the text, its boxes and the search as in a file not
/// encrypted, the page drawn; copying as the owner says, by bit 5 of /P alone (the file that
/// allows it forbids printing and changing; the one that forbids it keeps bit 10, the one
/// pdfium-render reads for revisions 3 and 4).
#[test]
#[ignore = "needs PDFium and the collection: EYECANSEE_PDFIUM_DIR, EYECANSEE_TEST_FILES"]
fn aes_256_with_only_the_owners_password() {
    let Some(files) = collection() else { return };
    let mut pages = pdfium();
    for (name, allowed) in [("r6-owner-nocopy", false), ("r6-owner-copy", true), ("r5-owner-nocopy", false), ("r5-owner-copy", true)] {
        let pdf = files.join(format!("pdf/enc-aes256-{name}.pdf"));
        assert!(pdf.is_file(), "{} is missing: made by pdf/genera_pdf.py", pdf.display());
        let (copy, size, c) = chars(&mut pages, &pdf, 0);
        assert_eq!((copy, size), (allowed, (612.0, 792.0)), "{name}");
        // «H» at x 72, its line holding the base line 92 points from the top (y 700 of 792).
        let h = box_of(&c, 'H');
        assert!((h[0] - 72.0).abs() < 1.5 && h[1] < 92.0 && h[3] > 92.0 && h[1] > 62.0, "{name}: {h:?}");
        assert!(c.iter().all(|b| inside(b.bounds, size)), "{name}: {c:?}");
        let Answer::Text { copy, pages: text } = pages.text(&pdf, (0, 0), (1, u32::MAX)) else { panic!("{name}") };
        assert_eq!(copy, allowed, "{name}");
        assert!(text[0].1.starts_with("Hello world\nLa cooperazione internazionale è Perché no\nPagina 1."), "{name}: {text:?}");
        assert!(text[1].1.starts_with("Seconda pagina, perche no\n"), "{name}: {text:?}");
        let Answer::Found { pages: found, total: 2 } = pages.find(&pdf, 0, 9, ALL, "internazionale") else { panic!("{name}") };
        let (first, count, boxes) = &found[0].hits[0];
        assert_eq!((found[0].hits.len(), text_of(&c, *first, *count).as_str(), boxes.len()), (1, "inter\u{2}nazionale", 2), "{name}");
        assert!(boxes[0][3] <= boxes[1][1] + 1.0, "{name}: {boxes:?}");
        let Answer::Found { pages: found, .. } = pages.find(&pdf, 0, 9, ALL, "perche") else { panic!("{name}") };
        assert_eq!(found.iter().map(|p| p.hits.len()).collect::<Vec<_>>(), [1, 1], "{name}");
        assert!(matches!(pages.render(&pdf, 0, 300, None), Answer::Image { engine: "pdfium", .. }), "{name}");
        // pdfium-render does not know revisions 5 and 6: `copy_allowed` asks PDFium itself.
        let lib = pages.pdfium.unwrap();
        let doc = lib.load_pdf_from_file(&pdf, None).unwrap();
        assert!(doc.permissions().security_handler_revision().is_err(), "pdfium-render knows R{}: read copy_allowed again", &name[1..2]);
        assert_eq!(text::copy_allowed(lib, &doc, &pdf, None), allowed, "{name}");
    }
}

/// A file that needs a password to open (AES-256 R6 and R5, RC4 of 40 bits): every request says
/// so, also with hayro behind PDFium.
#[test]
#[ignore = "needs PDFium and the collection: EYECANSEE_PDFIUM_DIR, EYECANSEE_TEST_FILES"]
fn a_password_to_open_is_said() {
    let Some(files) = collection() else { return };
    let mut pages = pdfium();
    for name in ["enc-aes256-r6-user", "enc-aes256-r5-user", "enc-aes256-user", "enc-rc4-40-user"] {
        let pdf = files.join(format!("pdf/{name}.pdf"));
        assert!(pdf.is_file(), "{} is missing: made by pdf/genera_pdf.py", pdf.display());
        let answers = [pages.count(&pdf), pages.sizes(&pdf), pages.render(&pdf, 0, 300, None), pages.chars(&pdf, 0), pages.text(&pdf, (0, 0), (0, u32::MAX)), pages.find(&pdf, 0, 9, ALL, "a")];
        for a in answers {
            assert!(matches!(a, Answer::Error(Code::Password, _)), "{name}: {a:?}");
        }
    }
}

/// Characters past U+FFFF (an emoji, a mathematical letter, two CJK ideographs of extension B):
/// PDFium 8193 gives each as a UTF-16 pair, also on Linux (seen on 7/12/2026), and the engine
/// marks the second half (flag 4). The text has them whole, the search finds them, a range
/// ending between the halves has the whole character.
#[test]
#[ignore = "needs PDFium: EYECANSEE_PDFIUM_DIR=<folder of libpdfium.so>"]
fn characters_past_the_basic_plane() {
    let dir = Dir::new("text-astral");
    let mut pages = pdfium();
    let pdf = dir.file("astral.pdf", &astral_pdf());
    let (_, size, c) = chars(&mut pages, &pdf, 0);
    let rare = c.iter().filter(|b| b.ch.code() > 0xFFFF).count();
    let halves: Vec<_> = c.iter().enumerate().filter(|(_, b)| b.ch.flags() & CONTINUED != 0).map(|(i, _)| i).collect();
    eprintln!("{rare} characters past U+FFFF, {} given as two by PDFium", halves.len());
    assert_eq!(rare, 6, "{c:?}");
    assert!(halves.is_empty() || halves.len() == rare, "some pairs and not others: {c:?}");
    #[cfg(not(windows))]
    assert_eq!(halves.len(), rare, "PDFium gave them as pairs on Linux on 7/12/2026");
    for &i in &halves {
        assert!(c[i].ch.code() == 0 && c[i - 1].ch.code() > 0xFFFF && c[i].bounds == c[i - 1].bounds, "{:?} {:?}", c[i - 1], c[i]);
    }
    assert!(c.iter().all(|b| inside(b.bounds, size)), "{c:?}");
    let Answer::Text { pages: text, .. } = pages.text(&pdf, (0, 0), (0, u32::MAX)) else { panic!() };
    assert_eq!(text[0].1, "A😀B x𝐀y 𠀀𩸽 💩💩 end");
    let smile = c.iter().position(|b| b.ch.code() == 0x1F600).unwrap() as u32;
    let Answer::Text { pages: one, .. } = pages.text(&pdf, (0, smile), (0, smile + 1)) else { panic!() };
    assert_eq!(one[0].1, "😀", "a range ending between the halves");
    let hits = |pages: &mut Pages, q: &str| match pages.find(&pdf, 0, 1, ALL, q) {
        Answer::Found { pages: f, .. } => f[0].hits.iter().map(|h| text_of(&c, h.0, h.1)).collect::<Vec<_>>(),
        a => panic!("{a:?}"),
    };
    let pair = |s: &str| if halves.is_empty() { s.to_string() } else { s.chars().flat_map(|ch| [Some(ch), (ch as u32 > 0xFFFF).then_some('\0')]).flatten().collect() };
    assert_eq!(hits(&mut pages, "😀"), [pair("😀")]);
    assert_eq!(hits(&mut pages, "a😀b"), [pair("A😀B")]);
    // Letters are compared taken apart (NFKD), whatever the flags, as ligatures and wide letters:
    // the mathematical 𝐀 is an «A», and «A» finds it.
    assert_eq!(hits(&mut pages, "𝐀"), ["A".to_string(), pair("𝐀")]);
    let Answer::Found { pages: exact, .. } = pages.find(&pdf, 0, 1, Options::default(), "A") else { panic!() };
    assert_eq!(exact[0].hits.iter().map(|h| text_of(&c, h.0, h.1)).collect::<Vec<_>>(), ["A".to_string(), pair("𝐀")]);
    assert_eq!(hits(&mut pages, "𠀀𩸽"), [pair("𠀀𩸽")]);
    assert_eq!(hits(&mut pages, "💩"), [pair("💩"), pair("💩")], "two, one after the other");
}

/// One page with the line of `characters_past_the_basic_plane`: Helvetica, not embedded, its
/// codes 128 to 132 read through a /ToUnicode as characters past U+FFFF (drawn as bullets).
fn astral_pdf() -> Vec<u8> {
    let cmap = "/CIDInit /ProcSet findresource begin 12 dict begin begincmap /CMapName /Adobe-Identity-UCS def /CMapType 2 def\n\
        1 begincodespacerange <00> <FF> endcodespacerange\n1 beginbfrange <20> <7E> <0020> endbfrange\n\
        5 beginbfchar\n<80> <D83DDE00>\n<81> <D835DC00>\n<82> <D840DC00>\n<83> <D867DE3D>\n<84> <D83DDCA9>\nendbfchar\n\
        endcmap CMapName currentdict /CMap defineresource pop end end\n";
    let content = "BT /F1 24 Tf 72 700 Td (A\\200B x\\201y \\202\\203 \\204\\204 end) Tj ET\n";
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>".to_string(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding << /BaseEncoding /WinAnsiEncoding /Differences [128 /bullet /bullet /bullet /bullet /bullet] >> /ToUnicode 6 0 R >>".to_string(),
        format!("<< /Length {} >>\nstream\n{content}endstream", content.len()),
        format!("<< /Length {} >>\nstream\n{cmap}endstream", cmap.len()),
    ];
    let mut pdf = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (i, o) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        pdf.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
    }
    let xref = pdf.len();
    pdf.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes());
    for o in offsets {
        pdf.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    pdf.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objects.len() + 1).as_bytes());
    pdf
}

/// S8.1: a page of more characters than `MAX_CHARS` is a page without text for selecting, copying
/// and searching alike (its characters neither answered nor kept), the page after it as always.
#[test]
#[ignore = "needs PDFium: EYECANSEE_PDFIUM_DIR=<folder of libpdfium.so>"]
fn a_page_of_too_many_characters_has_no_text() {
    let dir = Dir::new("text-too-many");
    let mut pages = pdfium();
    // PDFium reads at most 32 767 bytes of a string: lines of 32 000 letters, past the limit together.
    let line = "A".repeat(32_000);
    let many: Vec<(f32, f32, &str)> = (0..crate::text::MAX_CHARS / 32_000 + 1).map(|i| (10.0, 790.0 - i as f32 * 20.0, line.as_str())).collect();
    let many = many.as_slice();
    let pdf = dir.file("many.pdf", &text_pdf(&[TextPage([0.0, 0.0, 600.0, 800.0], 0, many), TextPage([0.0, 0.0, 600.0, 800.0], 0, &[(100.0, 700.0, "Hello world")])]));
    let (_, _, chars0) = chars(&mut pages, &pdf, 0);
    assert!(chars0.is_empty(), "{} characters", chars0.len());
    assert_eq!(string(&chars(&mut pages, &pdf, 1).2), "Hello world");
    let Answer::Text { pages: text, .. } = pages.text(&pdf, (0, 0), (1, 99)) else { panic!() };
    assert_eq!(text, [(0, String::new()), (1, "Hello world".to_string())]);
    // Searched as read now and as kept, in a file opened again.
    for _ in 0..2 {
        let Answer::Found { pages: found, total: 2 } = pages.find(&pdf, 0, 2, ALL, "a") else { panic!() };
        assert_eq!(found.iter().map(|p| (p.page, p.chars, p.hits.len())).collect::<Vec<_>>(), [(0, 0, 0), (1, 11, 0)]);
        pages.forget();
    }
}

/// What the owner allows, printing and copying apart (engine 1.4): `enc-owner-only.pdf` forbids
/// both, the AES-256 files made by `pdf/genera_pdf.py` forbid one each, a file not encrypted
/// allows both.
#[test]
#[ignore = "needs PDFium and the collection: EYECANSEE_PDFIUM_DIR, EYECANSEE_TEST_FILES"]
fn printing_and_copying_as_the_owner_says() {
    let Some(files) = collection() else { return };
    let mut pages = pdfium();
    for (name, print, copy) in [
        ("enc-owner-only", false, false),
        ("enc-aes256-r6-owner-copy", false, true),
        ("enc-aes256-r6-owner-nocopy", true, false),
        ("enc-aes256-r5-owner-copy", false, true),
        ("enc-aes256-r5-owner-nocopy", true, false),
        ("rotate-mix", true, true),
    ] {
        let pdf = files.join(format!("pdf/{name}.pdf"));
        assert_eq!(pages.permissions(&pdf), Answer::Permissions { print, copy }, "{name}");
    }
}

