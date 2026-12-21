//! Japanese and Korean whose fonts are not in the PDF, on Windows (CJKW): the choice of the font, and
//! PDFs made here drawn with PDFium.

use std::path::Path;

use super::*;
use crate::pages::Pages;
use crate::protocol::Answer;
use crate::tests::pdf_of;

#[test]
fn a_font_without_the_letters_is_changed_for_one_of_windows() {
    let first = |charset, asked, got| instead(charset, asked, got).first().map(|n| n.to_str().unwrap());
    // What Windows gives without its optional fonts.
    assert_eq!(first(JAPANESE, "KozMinPr6N-Regular", "MingLiU-ExtB"), Some("MS PGothic"));
    assert_eq!(first(JAPANESE, "MS-PMincho", "MingLiU-ExtB"), Some("MS PGothic"));
    assert_eq!(first(JAPANESE, "MS-Mincho", "MingLiU-ExtB"), Some("MS Gothic"));
    assert_eq!(first(KOREAN, "HYSMyeongJo-Medium", "Ebrima"), Some("Malgun Gothic"));
    // A name not told is not a font known to have them.
    assert_eq!(first(KOREAN, "Batang", ""), Some("Malgun Gothic"));
    // The font asked for, whatever it is, or one that has the letters.
    assert_eq!(first(JAPANESE, "Kozuka Mincho Pr6N", "kozuka mincho pr6n"), None);
    assert_eq!(first(JAPANESE, "KozMinPr6N-Regular", "MS PMincho"), None);
    assert_eq!(first(JAPANESE, "MSGothic", "MS Gothic"), None);
    assert_eq!(first(KOREAN, "HYSMyeongJo-Medium", "Gulim"), None);
    // Nothing else is looked at: Latin (0, 1), symbols (2), Chinese (134, 136).
    for charset in [0, 1, 2, 134, 136] {
        assert_eq!(first(charset, "NoSuchFontOfTheTests", "Ebrima"), None, "{charset}");
    }
}

/// A page with `letters` and nothing else, in the font `name`, not in the file, of Adobe's
/// characters `ordering` for the PDF's `encoding` (UCS2).
fn cjk_pdf(name: &str, ordering: &str, encoding: &str, letters: &str) -> Vec<u8> {
    let hex: String = letters.encode_utf16().map(|u| format!("{u:04x}")).collect();
    let content = format!("BT /F1 40 Tf 20 40 Td <{hex}> Tj ET");
    pdf_of(&[
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 110] /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>".into(),
        format!("<< /Type /Font /Subtype /Type0 /BaseFont /{name}-{encoding} /Encoding /{encoding} /DescendantFonts [6 0 R] >>"),
        format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()),
        format!("<< /Type /Font /Subtype /CIDFontType0 /BaseFont /{name} /CIDSystemInfo << /Registry (Adobe) /Ordering ({ordering}) /Supplement 2 >> /DW 1000 >>"),
    ])
}

/// Three letters in fonts Windows has not, and in two it has, are drawn: no page is blank. On a
/// Windows with the optional Japanese and Korean fonts it says nothing (it passed there before too).
#[test]
#[ignore = "needs PDFium, and a Windows without the optional Japanese and Korean fonts: EYECANSEE_PDFIUM_DIR=<folder of pdfium.dll>"]
fn japanese_and_korean_not_in_the_pdf_are_drawn() {
    let lib = std::env::var_os("EYECANSEE_PDFIUM_DIR").expect("EYECANSEE_PDFIUM_DIR");
    let mut pages = Pages::new(Some(Path::new(&lib)));
    assert!(pages.has_pdfium());
    let file = std::env::temp_dir().join(format!("ecs-pdf-engine-cjk-{}.pdf", std::process::id()));
    let (japanese, korean) = (("Japan1", "UniJIS-UCS2-H", "日本語"), ("Korea1", "UniKS-UCS2-H", "한국어"));
    let fonts = [
        ("MS-Gothic", japanese),
        ("MalgunGothic", korean),
        ("KozMinPr6N-Regular", japanese),
        ("MS-Mincho", japanese),
        ("HYSMyeongJo-Medium", korean),
        ("Gulim", korean),
    ];
    let mut blank = Vec::new();
    for (name, (ordering, encoding, letters)) in fonts {
        std::fs::write(&file, cjk_pdf(name, ordering, encoding, letters)).unwrap();
        let drawn = pages.render(&file, 0, 600, None);
        std::fs::remove_file(&file).unwrap();
        let Answer::Image { engine: "pdfium", rgba, .. } = drawn else { panic!("{name} not drawn by PDFium: {drawn:?}") };
        let dark = rgba.chunks(4).filter(|p| p[0] < 128).count();
        eprintln!("{name}: {dark} dark pixels");
        // Hundreds with the letters, 0 without.
        if dark < 200 {
            blank.push(name);
        }
    }
    assert!(blank.is_empty(), "blank: {blank:?}");
}
