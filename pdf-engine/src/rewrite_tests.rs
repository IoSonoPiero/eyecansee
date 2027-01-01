//! PDFs written anew (engine 1.5, `writable` and `rebuild`), all made here: every name, word and
//! value in them is made up. PDFium writes them, given the folder of its library in
//! `EYECANSEE_PDFIUM_DIR`: one test at a time, as pdfium-render loads it once in a program.

use hayro::hayro_syntax::Pdf;
use hayro::hayro_syntax::object::{MaybeRef, Object};

use super::*;
use crate::protocol::{self, Request};
use crate::tests::{one_page, pdf_of, three_pages};

/// The engine with PDFium, the files given to it (protocol 3): nothing here is on the disk.
pub(crate) fn engine() -> Pages {
    let lib = std::env::var_os("EYECANSEE_PDFIUM_DIR").expect("EYECANSEE_PDFIUM_DIR");
    let mut pages = Pages::new(Some(Path::new(&lib)));
    assert_eq!(pages.speak(3), Answer::Protocol(3, true));
    pages
}

pub(crate) fn give(pages: &mut Pages, name: &str, bytes: &[u8]) {
    assert_eq!(pages.give(name.into(), bytes.len() as u64, &mut &*bytes), Some(Answer::Given(bytes.len() as u64)));
}

pub(crate) fn rebuild(pages: &mut Pages, name: &str, n: u32, plan: &str) -> Answer {
    pages.rebuild(Path::new(name), n, &super::plan(plan.as_bytes()).unwrap())
}

/// The new file, its pages as many as the answer says, given to the engine as `new.pdf`.
pub(crate) fn made(pages: &mut Pages, name: &str, n: u32, plan: &str) -> Vec<u8> {
    let Answer::Pdf { pages: count, bytes, stuck: false, words: false } = rebuild(pages, name, n, plan) else { panic!("{plan}: {:?}", rebuild(pages, name, n, plan)) };
    give(pages, "new.pdf", &bytes);
    assert_eq!(pages.count(Path::new("new.pdf")), Answer::Pages(count));
    bytes
}

/// The text of each page of the file, its line ends as spaces.
pub(crate) fn texts(pages: &mut Pages, name: &str) -> Vec<String> {
    let Answer::Text { pages, .. } = pages.text(Path::new(name), (0, 0), (u32::MAX, u32::MAX)) else { panic!("no text") };
    pages.into_iter().map(|(_, t)| t.replace('\n', " ")).collect()
}

fn sizes(pages: &mut Pages, name: &str) -> Vec<(f32, f32)> {
    let Answer::Sizes(s) = pages.sizes(Path::new(name)) else { panic!("no sizes") };
    s
}

fn hex(s: &str) -> String {
    s.bytes().map(|b| format!("{b:02X}")).collect()
}

pub(crate) fn stream(dict: &str, data: &str) -> String {
    format!("<< {dict} /Length {} >>\nstream\n{data}\nendstream", data.len())
}

/// The content of a page that shows `words`, written in hexadecimal in the file (PDFium copies a
/// stream with a filter as it is: its bytes are found again in the new file by a plain search).
pub(crate) fn shown(words: &str) -> String {
    stream("/Filter /ASCIIHexDecode", &(hex(&format!("BT /F 12 Tf 20 100 Td ({words}) Tj ET")) + ">"))
}

/// Everything there is to read in a PDF: its bytes as they are, those of every hexadecimal run of
/// it, every stream decoded, and every text of its objects, whatever way it is written; and how many
/// objects are in it which its table does not list.
pub(crate) struct Everything {
    bytes: Vec<u8>,
    streams: Vec<Vec<u8>>,
    strings: Vec<Vec<u8>>,
    pub(crate) unlisted: usize,
}

impl Everything {
    pub(crate) fn of(bytes: &[u8]) -> Self {
        let pdf = Pdf::new(bytes.to_vec()).unwrap();
        let mut all = Everything { bytes: bytes.to_vec(), streams: Vec::new(), strings: Vec::new(), unlisted: 0 };
        let mut objects = 0;
        for o in pdf.objects() {
            objects += 1;
            all.read(&o);
        }
        // Those of these files have no « obj» inside a stream or a text.
        let written = bytes.windows(5).filter(|w| w[0].is_ascii_digit() && &w[1..] == b" obj").count();
        all.unlisted = written.saturating_sub(objects);
        all
    }

    fn read(&mut self, o: &Object) {
        let own = |o: MaybeRef<Object<'_>>, all: &mut Self| {
            if let MaybeRef::NotRef(o) = o {
                all.read(&o);
            }
        };
        match o {
            Object::String(s) => self.strings.push(s.as_bytes().to_vec()),
            Object::Dict(d) => d.entries().for_each(|(_, o)| own(o, self)),
            Object::Array(a) => a.raw_iter().for_each(|o| own(o, self)),
            Object::Stream(s) => {
                s.dict().entries().for_each(|(_, o)| own(o, self));
                self.streams.push(s.decoded().map(|d| d.to_vec()).unwrap_or_else(|_| s.raw_data().to_vec()));
            }
            _ => {}
        }
    }

    /// Whether `words` are anywhere, a byte or two for each letter.
    pub(crate) fn has(&self, words: &str) -> bool {
        let find = |hay: &[u8], needle: &[u8]| hay.windows(needle.len()).any(|w| w.eq_ignore_ascii_case(needle));
        let wide: Vec<u8> = words.encode_utf16().flat_map(u16::to_be_bytes).collect();
        [words.as_bytes(), &wide].into_iter().any(|w| {
            let hex: String = w.iter().map(|b| format!("{b:02X}")).collect();
            find(&self.bytes, w) || find(&self.bytes, hex.as_bytes()) || self.streams.iter().chain(&self.strings).any(|s| find(s, w))
        })
    }
}

/// `pdf` with objects written again in a second section at its end, as a program that saves only
/// what changed: the old ones stay in the bytes.
fn revised(mut pdf: Vec<u8>, size: usize, objects: &[(usize, String)]) -> Vec<u8> {
    let text = String::from_utf8_lossy(&pdf).into_owned();
    let before = text.rsplit("startxref\n").next().unwrap().lines().next().unwrap().to_string();
    let at: Vec<_> = objects
        .iter()
        .map(|(n, o)| {
            let at = pdf.len();
            pdf.extend_from_slice(format!("{n} 0 obj\n{o}\nendobj\n").as_bytes());
            (n, at)
        })
        .collect();
    let xref = pdf.len();
    pdf.extend_from_slice(b"xref\n");
    for (n, at) in at {
        pdf.extend_from_slice(format!("{n} 1\n{at:010} 00000 n \n").as_bytes());
    }
    pdf.extend_from_slice(format!("trailer\n<< /Size {size} /Root 1 0 R /Prev {before} >>\nstartxref\n{xref}\n%%EOF\n").as_bytes());
    pdf
}

/// Three pages with words of their own, each in a plain stream and in a hexadecimal one; the second
/// alone uses an image; and a first revision of the third page's words still in the bytes.
fn three_with_a_past() -> Vec<u8> {
    let page = |a: u32| format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] /Resources << /Font << /F 12 0 R >> /XObject << /I 13 0 R >> >> /Contents [{a} 0 R {} 0 R] >>", a + 1);
    let plain = |words: &str| stream("", &format!("BT /F 12 Tf 20 60 Td ({words}) Tj ET"));
    let one = |a: u32| page(a).replace("/XObject << /I 13 0 R >> ", "");
    let objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R 4 0 R 5 0 R] /Count 3 >>".to_string(),
        one(6),
        page(8),
        one(10),
        shown("ALPHA HEX"),
        plain("ALPHA PLAIN"),
        shown("BRAVO HEX"),
        stream("", "BT /F 12 Tf 20 60 Td (BRAVO PLAIN) Tj ET q 40 0 0 40 200 20 cm /I Do Q"),
        shown("CHARLIE HEX"),
        plain("OLDEST WORDS"),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string(),
        stream("/Type /XObject /Subtype /Image /Width 4 /Height 4 /ColorSpace /DeviceGray /BitsPerComponent 8 /Filter /ASCIIHexDecode", &(hex("PICTURE OF BRAVO") + ">")),
    ];
    let size = objects.len() + 1;
    revised(pdf_of(&objects), size, &[(11, plain("CHARLIE PLAIN"))])
}

/// A page taken out is not in the new file, in no form: its words, its image; nor what an older
/// revision of the file still held. The same when one page is taken out into a file of its own.
#[test]
#[ignore = "needs PDFium: EYECANSEE_PDFIUM_DIR=<folder of libpdfium.so>"]
fn a_page_taken_out_is_not_in_the_bytes() {
    let mut pages = engine();
    let original = three_with_a_past();
    give(&mut pages, "a.pdf", &original);
    assert_eq!(texts(&mut pages, "a.pdf"), ["ALPHA HEX ALPHA PLAIN", "BRAVO HEX BRAVO PLAIN", "CHARLIE HEX CHARLIE PLAIN"]);
    let all = Everything::of(&original);
    assert_eq!(all.unlisted, 1, "the older words");
    let (alpha, bravo) = (["ALPHA HEX", "ALPHA PLAIN"], ["BRAVO HEX", "BRAVO PLAIN", "PICTURE OF BRAVO"]);
    let charlie = ["CHARLIE HEX", "CHARLIE PLAIN"];
    let words = || alpha.into_iter().chain(bravo).chain(charlie);
    assert!(words().chain(["OLDEST WORDS"]).all(|w| all.has(w)), "the search finds what is there");
    for (plan, kept) in [("0 2", [&alpha[..], &charlie].concat()), ("1", bravo.to_vec()), ("2 0r1", [&alpha[..], &charlie].concat()), ("0-2", words().collect())] {
        let new = made(&mut pages, "a.pdf", 3, plan);
        eprintln!("{plan}: {} bytes, of {}", new.len(), original.len());
        let all = Everything::of(&new);
        assert_eq!(all.unlisted, 0, "{plan}");
        for w in words().chain(["OLDEST WORDS"]) {
            assert_eq!(all.has(w), kept.contains(&w), "{plan}: {w}");
        }
    }
}

/// A PDF of four pages, `ALPHA` to `DELTA`, with what hangs from the catalog: bookmarks, a form
/// (a field on the first page, one on the third), layers, page labels, an attachment, XMP, the
/// words for those who cannot see a picture of the third page; a comment on the third page.
fn furnished() -> Vec<u8> {
    let page = |content: u32, more: &str| format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] /Resources << /Font << /F 11 0 R >> /Properties << /L 12 0 R >> >> /Contents {content} 0 R {more} >>");
    let field = |name: &str, value: &str, page: u32, look: u32| {
        format!("<< /Type /Annot /Subtype /Widget /FT /Tx /T ({name}) /V ({value}) /DA (/F 12 Tf 0 g) /Rect [20 20 200 40] /F 4 /P {page} 0 R /AP << /N {look} 0 R >> >>")
    };
    let look = |words: &str| stream("/Type /XObject /Subtype /Form /BBox [0 0 180 20] /Resources << /Font << /F 11 0 R >> >> /Filter /ASCIIHexDecode", &(hex(&format!("BT /F 12 Tf 2 5 Td ({words}) Tj ET")) + ">"));
    let mark = |title: &str, page: u32, more: &str| format!("<< /Title ({title}) /Parent 13 0 R /Dest [{page} 0 R /Fit] {more} >>");
    pdf_of(&[
        "<< /Type /Catalog /Pages 2 0 R /Outlines 13 0 R /AcroForm << /Fields [17 0 R 18 0 R] /DA (/F 12 Tf 0 g) /DR << /Font << /F 11 0 R >> >> >> /OCProperties << /OCGs [12 0 R 21 0 R] /D << /Order [12 0 R 21 0 R] /OFF [21 0 R] >> >> /PageLabels << /Nums [0 << /S /r >> 2 << /S /D /P (Label-) >>] >> /Names << /EmbeddedFiles << /Names [(note.txt) 22 0 R] >> >> /Metadata 24 0 R /Lang (en-GB) /MarkInfo << /Marked true >> /StructTreeRoot 25 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R 4 0 R 5 0 R 6 0 R] /Count 4 >>".to_string(),
        page(7, "/Annots [17 0 R]"),
        page(8, "/Rotate 90"),
        page(9, "/Annots [18 0 R 27 0 R] /StructParents 0"),
        page(10, ""),
        shown("ALPHA"),
        shown("BRAVO"),
        shown("CHARLIE"),
        shown("DELTA"),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string(),
        "<< /Type /OCG /Name (Shown layer) >>".to_string(),
        "<< /Type /Outlines /First 14 0 R /Last 16 0 R /Count 3 >>".to_string(),
        mark("Bookmark one", 3, "/Next 15 0 R"),
        mark("Bookmark three", 5, "/Prev 14 0 R /Next 16 0 R"),
        mark("Bookmark four", 6, "/Prev 15 0 R"),
        field("FieldOne", "ValueOne", 3, 19),
        field("FieldThree", "ValueThree", 5, 20),
        look("ValueOne"),
        look("ValueThree"),
        "<< /Type /OCG /Name (Hidden layer) >>".to_string(),
        "<< /Type /Filespec /F (note.txt) /UF (note.txt) /EF << /F 23 0 R >> >>".to_string(),
        stream("/Type /EmbeddedFile", "ATTACHED WORDS"),
        stream("/Type /Metadata /Subtype /XML", "<?xpacket begin='' id='x'?><x:xmpmeta xmlns:x='adobe:ns:meta/'>XMP WORDS</x:xmpmeta><?xpacket end='w'?>"),
        "<< /Type /StructTreeRoot /K 26 0 R /ParentTree << /Nums [0 [26 0 R]] >> >>".to_string(),
        "<< /Type /StructElem /S /Figure /P 25 0 R /Pg 5 0 R /K 0 /Alt (AltThree) >>".to_string(),
        "<< /Type /Annot /Subtype /Text /Rect [250 150 270 170] /Contents (CommentThree) /P 5 0 R >>".to_string(),
    ])
}

/// The titles of the bookmarks of `bytes`, and the page each goes to.
fn bookmarks(pages: &Pages, bytes: &[u8]) -> Vec<(String, Option<i32>)> {
    let doc = pages.pdfium.unwrap().load_pdf_from_byte_slice(bytes, None).unwrap();
    doc.bookmarks().iter().map(|b| (b.title().unwrap(), b.destination().and_then(|d| d.page_index().ok()))).collect()
}

/// What is not a page stays in the new file when one page is turned, one taken out and two change
/// places: the bookmarks, with the page each goes to, the form with its values, the layers, the
/// attachment, the XMP, the page labels.
#[test]
#[ignore = "needs PDFium: EYECANSEE_PDFIUM_DIR=<folder of libpdfium.so>"]
fn bookmarks_forms_and_layers_stay() {
    let mut pages = engine();
    let original = furnished();
    give(&mut pages, "a.pdf", &original);
    let marks = |a, b, c| [("Bookmark one", a), ("Bookmark three", b), ("Bookmark four", c)].map(|(t, p)| (t.to_string(), p));
    assert_eq!(bookmarks(&pages, &original), marks(Some(0), Some(2), Some(3)));
    let layers = pages.layers(Path::new("a.pdf"));
    assert!(matches!(&layers, Answer::Layers(l) if l.rows.len() == 2 && l.rows[0].on && !l.rows[1].on), "{layers:?}");
    // Turned: the first page, and the second beyond the quarter it has; out: the third.
    let new = made(&mut pages, "a.pdf", 4, "3 1r2 0r1");
    eprintln!("{} bytes, of {}", new.len(), original.len());
    assert_eq!(texts(&mut pages, "new.pdf"), ["DELTA", "BRAVO", "ALPHA"].map(String::from));
    assert_eq!(sizes(&mut pages, "new.pdf"), [(300.0, 200.0), (200.0, 300.0), (200.0, 300.0)]);
    eprintln!("bookmarks: {:?}", bookmarks(&pages, &new));
    assert_eq!(bookmarks(&pages, &new), marks(Some(2), None, Some(0)));
    assert_eq!(pages.layers(Path::new("new.pdf")), layers);
    let all = Everything::of(&new);
    for w in ["FieldOne", "ValueOne", "ATTACHED WORDS", "note.txt", "XMP WORDS", "Label-", "en-GB", "Shown layer", "Hidden layer"] {
        assert!(all.has(w), "{w} is not in the new file");
    }
}

/// What is left of a page taken out: nothing of what is in the page (its words, a comment), nor its
/// field of the form with the value written in it and its look, nor the words that stand for a
/// picture (`forms`, `tags`); the title of its bookmark is, as the bookmarks stay (decided for
/// #453). Known, and so written here.
#[test]
#[ignore = "needs PDFium: EYECANSEE_PDFIUM_DIR=<folder of libpdfium.so>"]
fn what_is_left_of_a_page_taken_out() {
    let mut pages = engine();
    let original = furnished();
    give(&mut pages, "a.pdf", &original);
    let (gone, left) = (["CHARLIE", "CommentThree", "FieldThree", "ValueThree", "(ValueThree) Tj", "AltThree"], ["Bookmark three"]);
    let all = Everything::of(&original);
    assert!(gone.iter().chain(&left).all(|w| all.has(w)), "the search finds what is there");
    let new = made(&mut pages, "a.pdf", 4, "0-1 3");
    let all = Everything::of(&new);
    assert_eq!(all.unlisted, 0);
    assert_eq!(gone.map(|w| all.has(w)), [false; 6], "{gone:?}");
    assert_eq!(left.map(|w| all.has(w)), [true; 1], "{left:?}");
}

/// Four pages in groups that give them what they have not got: the first two their turn and their
/// font, the last its size; the third has a font of its own and no turn.
fn grouped() -> Vec<u8> {
    let page = |group: u32, content: u32, own: &str| format!("<< /Type /Page /Parent {group} 0 R /Contents {content} 0 R {own} >>");
    let font = "/Resources << /Font << /F 13 0 R >> >>";
    pdf_of(&[
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R 7 0 R 4 0 R] /Count 4 /MediaBox [0 0 300 200] >>".to_string(),
        format!("<< /Type /Pages /Parent 2 0 R /Kids [5 0 R 6 0 R] /Count 2 /Rotate 90 {font} >>"),
        "<< /Type /Pages /Parent 2 0 R /Kids [8 0 R] /Count 1 /MediaBox [0 0 250 400] >>".to_string(),
        page(3, 9, ""),
        page(3, 10, ""),
        page(2, 11, font),
        page(4, 12, font),
        shown("ALPHA"),
        shown("BRAVO"),
        shown("CHARLIE"),
        shown("DELTA"),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string(),
    ])
}

/// Pages moved out of their group, and into another, keep their font, their size and their turn:
/// PDFium alone loses what the group gave them (`inherit`).
#[test]
#[ignore = "needs PDFium: EYECANSEE_PDFIUM_DIR=<folder of libpdfium.so>"]
fn pages_moved_keep_what_their_group_gave() {
    let mut pages = engine();
    give(&mut pages, "a.pdf", &grouped());
    let (words, size) = (["ALPHA", "BRAVO", "CHARLIE", "DELTA"], [(200.0, 300.0), (200.0, 300.0), (300.0, 200.0), (250.0, 400.0)]);
    assert_eq!(texts(&mut pages, "a.pdf"), words);
    assert_eq!(sizes(&mut pages, "a.pdf"), size);
    for order in [&[3, 2, 1, 0][..], &[0, 2, 1, 3], &[0, 3, 1], &[2, 0, 1, 3], &[1, 0], &[0, 1, 2, 3], &[1, 3]] {
        let plan: Vec<String> = order.iter().map(usize::to_string).collect();
        made(&mut pages, "a.pdf", 4, &plan.join(" "));
        assert_eq!(texts(&mut pages, "new.pdf"), order.iter().map(|i| words[*i]).collect::<Vec<_>>(), "{plan:?}");
        assert_eq!(sizes(&mut pages, "new.pdf"), order.iter().map(|i| size[*i]).collect::<Vec<_>>(), "{plan:?}");
    }
    // Moved and turned: beyond the quarter its group gave it.
    made(&mut pages, "a.pdf", 4, "3 0r1");
    assert_eq!(sizes(&mut pages, "new.pdf"), [(250.0, 400.0), (300.0, 200.0)]);
}

/// Only the files whose groups give something are changed before their pages are moved; one that
/// would grow without end, or whose groups go in a circle, is refused.
#[test]
fn groups_are_followed() {
    let own = |pdf: Vec<u8>| inherit::own(&std::sync::Arc::new(pdf), None);
    assert_eq!(own(three_pages()), Ok(None));
    assert_eq!(own(furnished()), Ok(None));
    let new = own(grouped()).unwrap().unwrap();
    assert!(new.starts_with(&grouped()), "added at the end");
    let pdf = Pdf::new(new).unwrap();
    assert_eq!(pdf.pages().iter().map(|p| p.render_dimensions()).collect::<Vec<_>>(), [(200.0, 300.0), (200.0, 300.0), (300.0, 200.0), (250.0, 400.0)]);
    let round = pdf_of(&["<< /Type /Catalog /Pages 2 0 R >>", "<< /Type /Pages /Kids [3 0 R] /Count 1 >>", "<< /Type /Pages /Kids [2 0 R] /Count 1 /Rotate 90 >>"].map(String::from));
    assert!(own(round).is_err());
    assert!(own(b"not a PDF".to_vec()).is_err());
}

/// `grouped` with the key `/Rotate` of its first page, and of the group of the first two, written so.
fn turned_by(page: &str, group: &str) -> Vec<u8> {
    let text = String::from_utf8(grouped()).unwrap();
    let (kids, contents) = ("/Kids [5 0 R 6 0 R] /Count 2 /Rotate 90", "/Contents 9 0 R ");
    assert!(text.contains(kids) && text.contains(contents));
    let text = text.replace(kids, &format!("/Kids [5 0 R 6 0 R] /Count 2 {group}")).replace(contents, &format!("{contents}{page}"));
    // Its table made again: the objects have moved.
    let objects: Vec<String> = text.split(" 0 obj\n").skip(1).map(|o| o.split("\nendobj\n").next().unwrap().to_string()).collect();
    pdf_of(&objects)
}

/// P30b.2 (audit 30/12): a page's own turn written `/Rot#61te` is its turn, not another one beside
/// the group's; a page or a group that has it twice is not moved.
#[test]
fn a_turn_written_in_another_way_is_kept() {
    let own = |pdf: Vec<u8>| inherit::own(&std::sync::Arc::new(pdf), None);
    let sizes = |pdf: Vec<u8>| Pdf::new(pdf).unwrap().pages().iter().map(|p| p.render_dimensions()).collect::<Vec<_>>();
    let was = turned_by("/Rot#61te 0", "/Rotate 90");
    assert_eq!(sizes(was.clone())[..2], [(300.0, 200.0), (200.0, 300.0)]);
    let new = own(was.clone()).unwrap().unwrap();
    assert_eq!(sizes(new.clone()), sizes(was.clone()));
    let page = String::from_utf8_lossy(&new[was.len()..]).split(" 0 obj\n").find(|o| o.contains("/Contents 9 0 R")).unwrap().to_string();
    assert!(page.matches("/Rot").count() == 1 && page.contains("/Rotate 0"), "{page}");
    let group = own(turned_by("", "/Rot#61te 90")).unwrap().unwrap();
    assert_eq!(sizes(group), sizes(grouped()));
    for twice in [turned_by("/Rot#61te 0 /Rotate 180", "/Rotate 90"), turned_by("", "/Rot#61te 0 /Rotate 90")] {
        assert!(own(twice).is_err());
    }
}

/// The same with PDFium: the pages moved, each as it was turned.
#[test]
#[ignore = "needs PDFium: EYECANSEE_PDFIUM_DIR=<folder of libpdfium.so>"]
fn pdfium_moves_a_turn_written_in_another_way() {
    let mut pages = engine();
    give(&mut pages, "a.pdf", &turned_by("/Rot#61te 0", "/Rot#61te 90"));
    let size = [(300.0, 200.0), (200.0, 300.0), (300.0, 200.0), (250.0, 400.0)];
    assert_eq!(sizes(&mut pages, "a.pdf"), size);
    made(&mut pages, "a.pdf", 4, "1 0 2-3");
    assert_eq!(sizes(&mut pages, "new.pdf"), [size[1], size[0], size[2], size[3]]);
    assert_eq!(texts(&mut pages, "new.pdf"), ["BRAVO", "ALPHA", "CHARLIE", "DELTA"]);
    give(&mut pages, "b.pdf", &turned_by("/Rot#61te 0 /Rotate 180", "/Rotate 90"));
    assert!(matches!(rebuild(&mut pages, "b.pdf", 4, "1 0 2-3"), Answer::Error(Code::Write, _)));
}

/// A page the file lists twice is one page: turned in both its places, it turns once.
#[test]
#[ignore = "needs PDFium: EYECANSEE_PDFIUM_DIR=<folder of libpdfium.so>"]
fn a_page_listed_twice_turns_once() {
    let mut pages = engine();
    let page = |keys: &str| format!("<< /Type /Page /Parent 2 0 R {keys} >>");
    give(&mut pages, "a.pdf", &pdf_of(&[
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R 4 0 R 3 0 R] /Count 3 >>".into(),
        page("/MediaBox [0 0 300 200]"),
        page("/MediaBox [0 0 250 400] /Rotate 90"),
    ]));
    let (upright, turned) = ((300.0, 200.0), (200.0, 300.0));
    for (plan, size) in [("0-2r1", vec![turned, (250.0, 400.0), turned]), ("0r1 1 2r1", vec![turned, (400.0, 250.0), turned]), ("2r1 0r1", vec![turned; 2]), ("0-2r2", vec![upright, (400.0, 250.0), upright])] {
        made(&mut pages, "a.pdf", 3, plan);
        assert_eq!(sizes(&mut pages, "new.pdf"), size, "{plan}");
    }
}

/// PDFium counts a page each time the file lists it, hayro once: one that PDFium cannot open, after
/// it, is still that page when hayro measures and draws it, not the next.
#[test]
#[ignore = "needs PDFium: EYECANSEE_PDFIUM_DIR=<folder of libpdfium.so>"]
fn a_page_only_hayro_opens_after_one_listed_twice() {
    let mut pages = engine();
    let page = |kind: &str, size: &str| format!("<< /Type /{kind} /Parent 2 0 R /MediaBox [0 0 {size}] >>");
    give(&mut pages, "a.pdf", &pdf_of(&[
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R 3 0 R 4 0 R 5 0 R] /Count 4 >>".into(),
        page("Page", "300 200"),
        page("Made", "100 400"),
        page("Page", "500 100"),
    ]));
    assert_eq!(sizes(&mut pages, "a.pdf"), [(300.0, 200.0), (300.0, 200.0), (100.0, 400.0), (500.0, 100.0)]);
    let Answer::Image { width, height, engine, .. } = pages.render(Path::new("a.pdf"), 2, 400, None) else { panic!("not drawn") };
    assert_eq!((width, height, engine), (100, 400, "hayro"));
}

/// A plan is read as it is written, and nothing near it.
#[test]
fn plans_are_read() {
    let run = |first, last, turn| Run { first, last, turn };
    assert_eq!(plan(b"0-9 12r1 11 13-200"), Ok(vec![run(0, 9, 0), run(12, 12, 1), run(11, 11, 0), run(13, 200, 0)]));
    assert_eq!(plan(b"0-4r3"), Ok(vec![run(0, 4, 3)]));
    for bad in ["", " ", "0 ", " 0", "0  1", "x", "-1", "+1", "1-", "-", "2-1", "1-1", "1-2-3", "0r", "0r0", "0r4", "0r11", "0r1r1", "r1", "0,1", "0\n1", "4294967296", "0-4294967296", "1.0", "é"] {
        let said = plan(bad.as_bytes()).expect_err(bad);
        assert!(said.starts_with("bad plan"), "{bad:?}: {said}");
    }
    assert!(plan(b"\xff").is_err_and(|e| e.starts_with("bad plan")));
}

/// Each page of the file at most once; none it has not got, without counting up to it.
#[test]
fn plans_are_held_to_the_file() {
    let sheets = |text: &str, pages| super::sheets(&plan(text.as_bytes()).unwrap(), pages);
    assert_eq!(sheets("3 0-1r2", 4), Ok(vec![(3, 0), (0, 2), (1, 2)]));
    for twice in ["0 0", "0-3 2", "2r1 0-3"] {
        assert!(matches!(sheets(twice, 4), Err(Answer::Error(Code::Request, e)) if e.starts_with("bad plan")), "{twice}");
    }
    for past in ["4", "0-4", "0 4000000000", "0-4294967295", "4294967295"] {
        assert!(matches!(sheets(past, 4), Err(Answer::Error(Code::Page, _))), "{past}");
    }
    assert!(matches!(super::sheets(&[], 4), Err(Answer::Error(Code::Request, e)) if e.starts_with("bad plan")));
}

#[test]
fn requests_and_answers_of_the_new_file() {
    let mut input: &[u8] = b"writable 5\na.pdfrebuild 12 7 12\n0-9 11rb.pdfrebuild 3 5 10\n2r1 0c.pdfrebuild 3 9 5\nd.pdfrebuild x 1 6\n0e.pdfpages 5\nf.pdf";
    let mut next = || protocol::read_request(&mut input).unwrap();
    assert_eq!(next(), Ok(Request::Writable("a.pdf".into())));
    assert!(next().is_err_and(|e| e.starts_with("bad plan")));
    let plan = vec![Run { first: 2, last: 2, turn: 1 }, Run { first: 0, last: 0, turn: 0 }];
    assert_eq!(next(), Ok(Request::Rebuild { path: "c.pdf".into(), pages: 3, plan }));
    assert!(next().is_err_and(|e| e.starts_with("bad plan")), "a plan longer than the bytes");
    assert!(next().is_err());
    assert_eq!(next(), Ok(Request::Pages("f.pdf".into())), "what is wrong is read past");
    let mut out = Vec::new();
    for a in [
        Answer::Writable { pdfium: true, change: false, signatures: 2, pages: 7 },
        Answer::Pdf { pages: 3, bytes: b"%PDF\n".to_vec(), stuck: true, words: false },
        Answer::Pdf { pages: 1, bytes: b"x\n".to_vec(), stuck: false, words: true },
        Answer::Pdf { pages: 1, bytes: b"x\n".to_vec(), stuck: true, words: true },
        Answer::Error(Code::Write, "why".into()),
    ] {
        protocol::write_answer(&mut out, &a).unwrap();
    }
    assert_eq!(String::from_utf8(out).unwrap(), "writable 1 0 2 7\npdf 3 5 1\n%PDF\npdf 1 2 2\nx\npdf 1 2 3\nx\nerror write why\n");
}

/// Longer for a file written anew alone: its limit is not the other requests'.
#[test]
fn a_new_file_has_more_time() {
    assert_eq!(crate::limit(&Ok(Request::Rebuild { path: "a".into(), pages: 1, plan: Vec::new() })).as_secs(), 120);
    assert_eq!(crate::limit(&Ok(Request::Writable("a".into()))).as_secs(), 20);
    assert_eq!(crate::limit(&Err(String::new())).as_secs(), 20);
}

/// A new file whose form is not the one meant is not taken.
#[test]
fn a_form_that_is_not_as_meant_is_seen() {
    assert_eq!(as_meant(three_pages(), None, &[]), Some(three_pages()));
    assert_eq!(as_meant(three_pages(), None, &[(b"Field".to_vec(), b"Value".to_vec())]), None);
    assert_eq!(as_meant(b"not a PDF".to_vec(), None, &[]), None);
}

/// The new file stops at its limit, and PDFium is told to.
#[test]
fn the_new_file_has_a_ceiling() {
    let mut out = Out { version: 1, write: write_block, bytes: Vec::new(), most: 8, full: false };
    let mut write = |b: &[u8]| {
        // SAFETY: `out` and the bytes live until the call returns.
        let done = unsafe { write_block(&raw mut out, b.as_ptr().cast(), b.len() as c_ulong) };
        (done, out.bytes.len(), out.full)
    };
    assert_eq!(write(b"12345"), (1, 5, false));
    assert_eq!(write(b""), (1, 5, false));
    assert_eq!(write(b"678"), (1, 8, false));
    assert_eq!(write(b"9"), (0, 8, true));
    assert_eq!(write(b""), (0, 8, true), "nor anything after");
}

/// Without PDFium, as a file only hayro opens: said beforehand, and refused.
#[test]
fn only_pdfium_writes() {
    let mut pages = Pages::new(None);
    pages.speak(2);
    give(&mut pages, "a.pdf", &three_pages());
    assert_eq!(pages.writable(Path::new("a.pdf")), Answer::Writable { pdfium: false, change: true, signatures: 0, pages: 3 });
    assert!(matches!(rebuild(&mut pages, "a.pdf", 3, "0"), Answer::Error(Code::Write, _)));
    // Other pages than EyeCanSee thinks: another program changed the file meanwhile.
    assert!(matches!(rebuild(&mut pages, "a.pdf", 4, "0"), Answer::Error(Code::Page, _)));
    assert!(matches!(rebuild(&mut pages, "a.pdf", 2, "0"), Answer::Error(Code::Page, _)));
    for a in [pages.writable(Path::new("b.pdf")), rebuild(&mut pages, "b.pdf", 3, "0")] {
        assert!(matches!(a, Answer::Error(Code::Absent, _)), "{a:?}");
    }
    give(&mut pages, "locked.pdf", LOCKED);
    for a in [pages.writable(Path::new("locked.pdf")), rebuild(&mut pages, "locked.pdf", 2, "0")] {
        assert!(matches!(a, Answer::Error(Code::Password, _)), "{a:?}");
    }
}

/// AES-256 R6, its user's password and its owner's: `password_tests`.
const LOCKED: &[u8] = include_bytes!("fixtures/locked-r6.pdf");

/// A file that asks a password asks the same ones once written anew, and opens with nothing else.
#[test]
#[ignore = "needs PDFium: EYECANSEE_PDFIUM_DIR=<folder of libpdfium.so>"]
fn a_locked_file_stays_locked() {
    let mut pages = engine();
    let pw = |s: &str| Password(s.to_string());
    for by in ["pässwörd€", "owner"] {
        give(&mut pages, "a.pdf", LOCKED);
        assert_eq!(pages.unlock(Path::new("a.pdf"), &pw(by)), Answer::Pages(2));
        let Answer::Pdf { pages: 2, bytes, stuck: false, words: false } = rebuild(&mut pages, "a.pdf", 2, "1 0r1") else { panic!("{by}: not written") };
        // A name of its own each time: the engine keeps a password with the path.
        let name = format!("new {by}.pdf");
        give(&mut pages, &name, &bytes);
        for no in ["", "wrong"] {
            assert!(matches!(pages.unlock(Path::new(&name), &pw(no)), Answer::Error(Code::Password, _)), "{by}: opened with {no:?}");
        }
        for yes in ["pässwörd€", "owner"] {
            assert_eq!(pages.unlock(Path::new(&name), &pw(yes)), Answer::Pages(2), "{by}, {yes}");
            let t = texts(&mut pages, &name);
            // On a page turned PDFium gives the lines in another order.
            assert!(t[0].starts_with("Second page") && t[1].contains("Hello world"), "{t:?}");
            assert_eq!(sizes(&mut pages, &name), [(612.0, 792.0), (792.0, 612.0)]);
            assert_eq!(pages.permissions(Path::new(&name)), Answer::Permissions { print: false, copy: false }, "what the owner forbids stays");
        }
    }
}

/// A new file of which one page came out wrong is refused, whichever page it is: blank, with half of
/// what is drawn on it, or not a page. What is blank in the original too is no reason.
#[test]
#[ignore = "needs PDFium: EYECANSEE_PDFIUM_DIR=<folder of libpdfium.so>"]
fn a_new_file_with_one_page_wrong_is_refused() {
    use crate::locked_tests::{Encrypt, locked, three_and_one_more};
    let lib = engine().pdfium.unwrap();
    let file = |changes: &[(usize, &str)]| {
        let mut objects = three_and_one_more();
        changes.iter().for_each(|(n, to)| objects[n - 1] = to.to_string());
        locked(&objects, false, Encrypt::Apart)
    };
    let blank = stream("", "");
    let was = |pdf: &[u8]| Raw::open(lib, pdf, None).unwrap().locked(0..3);
    let good = file(&[]);
    assert_eq!(was(&good), Some((2, vec![1; 3])));
    assert!(checked(lib, &good, None, 3, &was(&good)).is_ok());
    let refused = |new: &[u8], was: &Locked| matches!(checked(lib, new, None, 3, was), Err(Answer::Error(Code::Write, why)) if why == "the new file cannot be read");
    // The contents of the pages are the objects 6 to 8; the pages, 3 to 5.
    for page in 0..3 {
        assert!(refused(&file(&[(6 + page, &blank)]), &was(&good)), "page {page} blank");
        // The first page blank in the original: the others are looked at all the same.
        let first = file(&[(6, &blank)]);
        assert!(checked(lib, &first, None, 3, &was(&first)).is_ok());
        assert_eq!(refused(&file(&[(6, &blank), (6 + page, &blank)]), &was(&first)), page > 0, "page {page} blank after a blank one");
    }
    let two = stream("", "BT /F 12 Tf 20 100 Td (ALPHA) Tj ET 0 0 9 9 re f");
    assert!(refused(&good, &was(&file(&[(7, &two)]))), "half of what was drawn");
    assert!(refused(&file(&[(4, "null")]), &was(&good)), "not a page");
}

/// What a file says of itself before it is written: signatures made, not fields to sign; what its
/// owner forbids, by /P of revisions 2 and 3 (RC4, no password to open: /O and /ID made up, /U
/// computed for them).
#[test]
#[ignore = "needs PDFium: EYECANSEE_PDFIUM_DIR=<folder of libpdfium.so>"]
fn signatures_and_what_the_owner_allows() {
    let mut pages = engine();
    let mut asked = |pdf: &[u8]| {
        give(&mut pages, "a.pdf", pdf);
        match pages.writable(Path::new("a.pdf")) {
            Answer::Writable { pdfium: true, change, signatures, pages: 1 } => (change, signatures),
            a => panic!("{a:?}"),
        }
    };
    assert_eq!(asked(&one_page()), (true, 0));
    // One field signed (its contents not a real signature), one still to sign.
    let field = |name: &str, more: &str| format!("<< /Type /Annot /Subtype /Widget /FT /Sig /T ({name}) /Rect [0 0 50 20] /P 3 0 R {more} >>");
    let signed = |fields: &str| {
        pdf_of(&[
            format!("<< /Type /Catalog /Pages 2 0 R /AcroForm << /SigFlags 3 /Fields [{fields}] >> >>"),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
            format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /Annots [{fields}] >>"),
            field("Made", "/V 6 0 R"),
            field("ToSign", ""),
            "<< /Type /Sig /Filter /Adobe.PPKLite /SubFilter /adbe.pkcs7.detached /ByteRange [0 10 20 10] /Contents <00112233> >>".to_string(),
        ])
    };
    assert_eq!(asked(&signed("5 0 R")), (true, 0), "a field to sign is no signature");
    assert_eq!(asked(&signed("4 0 R 5 0 R")), (true, 1));
    let zeros = "0".repeat(32);
    for (revision, p, u, change) in [
        (2, -4, "1CAC337202AC554E0B4E82D370E9A6D416946827AD6C190F1B25B8C5571C05CF".to_string(), true),
        (2, -12, "28F86539BB03AE8393A2868E49BA137DFF0454B412DEE63165DA369C9675A53A".to_string(), false),
        (3, -1036, format!("54DD2EDFABC47E7DDBCA408EB38569CB{zeros}"), false),
        (3, -12, format!("2D67E83FB2B32DA89FF62D113D2B8977{zeros}"), true),
        (3, -1028, format!("5E2FB1AB37498E50E44B00EF692A7AB9{zeros}"), true),
        (3, -24, format!("E21315543F0BC9BB442A8F2B02019482{zeros}"), true),
    ] {
        let length = if revision == 2 { "/V 1" } else { "/V 2 /Length 128" };
        let id = "22".repeat(16);
        let encrypt = format!("/Encrypt << /Filter /Standard {length} /R {revision} /P {p} /O <{}> /U <{u}> >> /ID [<{id}> <{id}>] >>\nstartxref", "11".repeat(32));
        let pdf = String::from_utf8(one_page()).unwrap().replace(">>\nstartxref", &encrypt);
        assert_eq!(asked(pdf.as_bytes()), (change, 0), "R{revision}, /P {p}");
    }
}

/// /P by itself: bit 11 counts from revision 3 on.
#[test]
fn bits_that_let_the_pages_change() {
    let all: c_ulong = 0xffff_fffc;
    let without = |bits: &[u32]| bits.iter().fold(all, |p, b| p & !(1 << (b - 1)));
    assert!(may_change(-1, 0), "not encrypted");
    for revision in [2, 3, 4, 5, 6] {
        assert!(may_change(revision, all) && may_change(revision, without(&[3, 5, 6, 9, 10, 11, 12])));
        assert_eq!(may_change(revision, without(&[4])), revision > 2);
        assert!(!may_change(revision, without(&[4, 11])));
    }
}

/// The file the viewer has open is drawn as before once it is written anew, and as it is, not as
/// the new one; another turn is added to the /Rotate it has.
#[test]
#[ignore = "needs PDFium: EYECANSEE_PDFIUM_DIR=<folder of libpdfium.so>"]
fn the_file_open_stays_as_it_was() {
    let mut pages = engine();
    give(&mut pages, "a.pdf", &three_pages());
    let path = Path::new("a.pdf");
    let look = |pages: &mut Pages| (0..3).map(|p| pages.render(path, p, 300, None)).collect::<Vec<_>>();
    let before = look(&mut pages);
    // 595 × 842, 842 × 595, and 595 × 842 with /Rotate 90.
    for (plan, want) in [("2r1 0", vec![(595.0, 842.0); 2]), ("2r3 1r1", vec![(595.0, 842.0); 2]), ("0r2 1r2 2r2", vec![(595.0, 842.0), (842.0, 595.0), (842.0, 595.0)])] {
        assert!(matches!(rebuild(&mut pages, "a.pdf", 3, plan), Answer::Pdf { .. }));
        assert!(look(&mut pages) == before, "{plan}: drawn otherwise");
        assert_eq!(pages.count(path), Answer::Pages(3));
        made(&mut pages, "a.pdf", 3, plan);
        assert_eq!(sizes(&mut pages, "new.pdf"), want, "{plan}");
    }
    assert!(matches!(rebuild(&mut pages, "a.pdf", 4, "0"), Answer::Error(Code::Page, _)));
}

/// A PDF is written anew the same before the fence is up and after `raise` (`fence_tests`,
/// `fence_windows_tests`): turned, moved, one page out. Without PDFium it cannot be, before or after.
pub(crate) fn the_same_once(raise: impl FnOnce()) {
    let lib = std::env::var_os("EYECANSEE_PDFIUM_DIR");
    let mut pages = Pages::new(lib.as_deref().map(Path::new));
    assert_eq!(pages.speak(2), Answer::Protocol(2, lib.is_some()));
    give(&mut pages, "a.pdf", &grouped());
    let before = rebuild(&mut pages, "a.pdf", 4, "3 1r1 0");
    raise();
    let after = rebuild(&mut pages, "a.pdf", 4, "3 1r1 0");
    if lib.is_none() {
        assert!(matches!((&before, &after), (Answer::Error(Code::Write, _), Answer::Error(Code::Write, _))), "{after:?}");
        return;
    }
    let (Answer::Pdf { bytes: before, .. }, Answer::Pdf { bytes: after, .. }) = (before, after) else { panic!("not written anew") };
    // Not their bytes: PDFium makes up the file's /ID each time.
    assert_eq!(before.len(), after.len());
    give(&mut pages, "new.pdf", &after);
    assert_eq!(texts(&mut pages, "new.pdf"), ["DELTA", "BRAVO", "ALPHA"]);
    assert_eq!(sizes(&mut pages, "new.pdf"), [(250.0, 400.0), (300.0, 200.0), (200.0, 300.0)]);
    println!("written anew behind the fence: {} bytes", after.len());
}

/// The times and the weight on the largest PDF of the collection (1 224 pages): the plans that touch
/// all of it, well within `REBUILD_LIMIT`.
#[test]
#[ignore = "needs PDFium and the collection: EYECANSEE_PDFIUM_DIR, EYECANSEE_TEST_FILES"]
fn the_largest_file_is_written_in_time() {
    let mut pages = engine();
    let files = std::env::var_os("EYECANSEE_TEST_FILES").expect("EYECANSEE_TEST_FILES");
    let data = std::fs::read(Path::new(&files).join("online/pdf/us-budget-1224p.pdf")).unwrap();
    give(&mut pages, "a.pdf", &data);
    assert_eq!(pages.count(Path::new("a.pdf")), Answer::Pages(1224));
    let backwards = (0..1224).rev().map(|p| p.to_string()).collect::<Vec<_>>().join(" ");
    let last = (0..1224).step_by(2).map(|p| format!("{p}r1")).collect::<Vec<_>>().join(" ");
    for (what, plan) in [("as it is", "0-1223"), ("all turned", "0-1223r1"), ("backwards", &backwards), ("half, turned", &last), ("one", "600")] {
        let t = std::time::Instant::now();
        let a = rebuild(&mut pages, "a.pdf", 1224, plan);
        let took = t.elapsed();
        let Answer::Pdf { pages: n, bytes, .. } = a else { panic!("{what}: {a:?}") };
        eprintln!("{what}: {n} pages in {took:?}, {} bytes, {} % of {}", bytes.len(), bytes.len() * 100 / data.len(), data.len());
        assert!(took < crate::REBUILD_LIMIT / 4, "{what}: {took:?}");
    }
}
