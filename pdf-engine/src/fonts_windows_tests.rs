//! Japanese and Korean whose fonts are not in the PDF, on Windows (CJKW): the choice of the font, and
//! PDFs made here drawn with PDFium.

use super::*;
use crate::fonts::tests::blank;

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

/// Three letters in fonts Windows has not, and in two it has, are drawn: no page is blank. On a
/// Windows with the optional Japanese and Korean fonts it says nothing (it passed there before too).
#[test]
#[ignore = "needs PDFium, and a Windows without the optional Japanese and Korean fonts: EYECANSEE_PDFIUM_DIR=<folder of pdfium.dll>"]
fn japanese_and_korean_not_in_the_pdf_are_drawn() {
    let (japanese, korean) = (("Japan1", "UniJIS-UCS2-H", "日本語"), ("Korea1", "UniKS-UCS2-H", "한국어"));
    let fonts = [
        ("MS-Gothic", japanese),
        ("MalgunGothic", korean),
        ("KozMinPr6N-Regular", japanese),
        ("MS-Mincho", japanese),
        ("HYSMyeongJo-Medium", korean),
        ("Gulim", korean),
    ];
    let blank = blank(&fonts);
    assert!(blank.is_empty(), "blank: {blank:?}");
}
