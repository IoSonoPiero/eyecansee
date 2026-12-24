//! The words the tags have for a page taken out (`tags`), and the comment they name, in the files
//! that are harder to change: encrypted, with an element listed twice, with a broken end. And in
//! those left as they are: a wrong /Count, a tree that cannot be followed. All made here and made up;
//! words with `Gone` are those of the page taken out alone.

use std::path::Path;

use hayro::hayro_syntax::Pdf;
use hayro::hayro_syntax::object::{Dict, ObjRef};

use crate::forms::without;
use crate::locked_tests::{Encrypt, locked};
use crate::pages::Bytes;
use crate::protocol::Answer;
use crate::rewrite::tests::{Everything, engine, give, rebuild, shown, texts};
use crate::tests::pdf_of;

/// The object of the element of the page taken out, and that of its comment.
const ELEMENT: usize = 12;
const COMMENT: usize = 14;

/// Three pages, each with a picture that has words standing for it; on the second also a comment
/// the tags name. With `field`, a field of a form there too.
fn told(field: bool) -> Vec<String> {
    let page = |i: usize, notes: &str| format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] /Resources << /Font << /F 9 0 R >> >> /Contents {} 0 R /Annots [{notes}] >>", 6 + i);
    let figure = |page: usize, kids: &str, words: &str| format!("<< /Type /StructElem /S /Figure /P 10 0 R /Pg {page} 0 R /K {kids} /Alt ({words}) /ID ({page}) >>");
    let form = if field { "/AcroForm << /Fields [15 0 R] /DA (/F 12 Tf 0 g) /DR << /Font << /F 9 0 R >> >> >>" } else { "" };
    let mut all = vec![
        format!("<< /Type /Catalog /Pages 2 0 R /MarkInfo << /Marked true >> /StructTreeRoot 10 0 R {form} >>"),
        "<< /Type /Pages /Kids [3 0 R 4 0 R 5 0 R] /Count 3 >>".into(),
        page(0, ""),
        page(1, if field { "14 0 R 15 0 R" } else { "14 0 R" }),
        page(2, ""),
        shown("ALPHA"),
        shown("BRAVO"),
        shown("CHARLIE"),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into(),
        "<< /Type /StructTreeRoot /K [11 0 R 12 0 R 13 0 R] >>".into(),
        figure(3, "0", "KeptOne"),
        figure(4, "[0 << /Type /OBJR /Obj 14 0 R >>]", "GoneAlt"),
        figure(5, "0", "KeptThree"),
        "<< /Type /Annot /Subtype /Text /Rect [250 150 270 170] /Contents (GoneComment) >>".into(),
    ];
    if field {
        all.push("<< /Type /Annot /Subtype /Widget /FT /Tx /T (GoneField) /V (GoneValue) /DA (/F 12 Tf 0 g) /Rect [20 20 200 40] /F 4 /P 4 0 R >>".into());
    }
    all
}

/// `told` with `from` of the object `n` as `to`, then `more` objects.
fn with(n: usize, from: &str, to: &str, more: &[String]) -> Vec<String> {
    let mut all = told(false);
    assert!(all[n - 1].contains(from), "{from}");
    all[n - 1] = all[n - 1].replace(from, to);
    all.extend_from_slice(more);
    all
}

/// The end of `pdf` from its last `startxref` on as `end`.
fn ended(pdf: Vec<u8>, end: &str) -> Vec<u8> {
    let at = pdf.windows(9).rposition(|w| w == b"startxref").unwrap();
    [&pdf[..at], end.as_bytes()].concat()
}

/// An element that holds another written inside it.
fn inside() -> Vec<String> {
    with(ELEMENT, "/K [", "/K [<< /Type /StructElem /S /Span /Pg 4 0 R /K 1 /ActualText (GoneInside) >> ", &[])
}

/// Elements in one another, deeper than what is followed.
fn deep() -> Vec<String> {
    let one = |kids: String| format!("<< /Type /StructElem /S /Sect /P 10 0 R {kids} >>");
    let more: Vec<_> = (16..160).map(|n| one(format!("/K {n} 0 R"))).chain([one(String::new())]).collect();
    with(10, "13 0 R]", "13 0 R 15 0 R]", &more)
}

/// Files from which everything goes: what they are, and whether they have a field, which an encrypted
/// one keeps.
fn cleaned() -> Vec<(String, Vec<u8>, bool)> {
    let mut all = vec![
        ("plain".to_string(), pdf_of(&told(false)), false),
        ("listed twice".into(), pdf_of(&with(10, "13 0 R]", "13 0 R 12 0 R]", &[])), false),
        ("a wrong place of the table".into(), ended(pdf_of(&told(false)), "startxref\n5\n%%EOF\n"), false),
        ("no place of the table".into(), ended(pdf_of(&told(false)), ""), false),
    ];
    for (packed, at, field) in [(false, Encrypt::Inside), (false, Encrypt::Apart), (true, Encrypt::Inside), (true, Encrypt::Apart)].into_iter().flat_map(|(p, a)| [(p, a, false), (p, a, true)]) {
        all.push((format!("encrypted, packed {packed}, {at:?}, field {field}"), locked(&told(field), packed, at), field));
    }
    all
}

/// Files left as they are.
fn left() -> Vec<(&'static str, Vec<u8>)> {
    let group = "<< /Type /Pages /Parent 2 0 R /Kids [3 0 R 4 0 R] /Count 7 >>".to_string();
    let round = "<< /Type /StructElem /S /Sect /P 10 0 R /K [15 0 R] >>".to_string();
    vec![
        ("one page too many", pdf_of(&with(2, "/Count 3", "/Count 4", &[]))),
        ("no count", pdf_of(&with(2, "/Count 3", "", &[]))),
        ("a group that miscounts", pdf_of(&with(2, "[3 0 R 4 0 R 5 0 R]", "[15 0 R 5 0 R]", &[group]))),
        ("too deep", pdf_of(&deep())),
        ("a circle", pdf_of(&with(10, "13 0 R]", "13 0 R 15 0 R]", &[round]))),
        ("an element inside another", pdf_of(&inside())),
        ("encrypted, its end broken", ended(locked(&told(false), false, Encrypt::Apart), "startxref\n5\n%%EOF\n")),
    ]
}

/// The new file without the second page: its bytes, `stuck` and `words`.
fn without_the_second(pages: &mut crate::pages::Pages, what: &str, pdf: &[u8]) -> (Vec<u8>, bool, bool) {
    give(pages, "a.pdf", pdf);
    let Answer::Pages(n) = pages.count(Path::new("a.pdf")) else { panic!("{what}: not opened") };
    let before = Everything::of(pdf);
    assert!(before.has("GoneAlt") && before.has("GoneComment"), "{what}: the search finds what is there");
    let plan = (0..n).filter(|p| *p != 1).map(|p| p.to_string()).collect::<Vec<_>>().join(" ");
    let a = rebuild(pages, "a.pdf", n, &plan);
    let Answer::Pdf { bytes, stuck, words, .. } = a else { panic!("{what}: {a:?}") };
    give(pages, "new.pdf", &bytes);
    assert_eq!(texts(pages, "new.pdf")[..2], ["ALPHA", "CHARLIE"], "{what}");
    (bytes, stuck, words)
}

/// The words and the comment of the page taken out are not in the new file, and nothing is said; the
/// words of the others are.
#[test]
#[ignore = "needs PDFium: EYECANSEE_PDFIUM_DIR=<folder of libpdfium.so>"]
fn the_words_go_from_harder_files() {
    let mut pages = engine();
    for (what, pdf, field) in cleaned() {
        let (bytes, stuck, words) = without_the_second(&mut pages, &what, &pdf);
        let all = Everything::of(&bytes);
        let has = ["GoneAlt", "GoneComment", "GoneValue", "KeptOne", "KeptThree"].map(|w| all.has(w));
        assert_eq!((has, stuck, words), ([false, false, field, true, true], field, false), "{what}");
    }
}

/// The words that stay are said, but not to an EyeCanSee that speaks protocol 2; nor of a file
/// without tags, nor when every page stays.
#[test]
#[ignore = "needs PDFium: EYECANSEE_PDFIUM_DIR=<folder of libpdfium.so>"]
fn the_words_that_stay_are_said() {
    let mut pages = engine();
    for (what, pdf) in left() {
        let (bytes, stuck, words) = without_the_second(&mut pages, what, &pdf);
        let all = Everything::of(&bytes);
        assert!(all.has("GoneAlt") || all.has("GoneInside"), "{what}: nothing left to be said");
        assert_eq!((stuck, words), (false, true), "{what}");
        let Answer::Pages(n) = pages.count(Path::new("a.pdf")) else { panic!("{what}") };
        assert!(matches!(rebuild(&mut pages, "a.pdf", n, &format!("0r1 1-{}", n - 1)), Answer::Pdf { words: false, .. }), "{what}: all its pages");
        assert_eq!(pages.speak(2), Answer::Protocol(2, true));
        assert!(!without_the_second(&mut pages, what, &pdf).2, "{what}: protocol 2");
        assert_eq!(pages.speak(3), Answer::Protocol(3, true));
    }
    let mut untagged = with(2, "/Count 3", "", &[]);
    untagged[0] = untagged[0].replace("/StructTreeRoot 10 0 R", "");
    assert!(!without_the_second(&mut pages, "no tags", &pdf_of(&untagged)).2);
}

/// The same without PDFium: what `without` writes for it, and what it says.
#[test]
fn the_words_go_or_are_said() {
    let taken = |pdf: &[u8]| without(&Bytes::new(pdf.to_vec()), None, &[true, false, true], || false);
    for (what, pdf, field) in cleaned().into_iter().filter(|(what, ..)| !what.contains("place of the table")) {
        let taken = taken(&pdf);
        assert_eq!((taken.stuck, taken.words, taken.fields.len()), (field, false, usize::from(field)), "{what}");
        let new = Pdf::new(taken.bytes.unwrap()).unwrap();
        let object = |n: usize| new.xref().get::<Dict>(ObjRef::new(n as u32, 0).into());
        assert!(object(ELEMENT).is_some_and(|e| e.contains_key(b"S") && !e.contains_key(b"Alt")), "{what}");
        assert!(object(COMMENT).is_none(), "{what}");
        let kept: Dict = object(ELEMENT + 1).unwrap();
        let alt = kept.get::<hayro::hayro_syntax::object::String>(b"Alt").unwrap();
        assert_eq!(alt.as_bytes(), b"KeptThree", "{what}");
    }
    for (what, pdf) in left() {
        assert!(taken(&pdf).words, "{what}");
    }
}
