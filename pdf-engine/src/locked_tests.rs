//! Encrypted PDFs written anew (`rewrite`), all made here: the ciphers and the writer of such files,
//! small ones for these tests alone, and what PDFium does wrong with some of them.

use std::path::Path;

use crate::pages::Pages;
use crate::protocol::{Answer, Code};
use crate::rewrite::tests::{engine, give, rebuild, shown, texts};

fn md5(data: &[u8]) -> [u8; 16] {
    const TURNS: [[u32; 4]; 4] = [[7, 12, 17, 22], [5, 9, 14, 20], [4, 11, 16, 23], [6, 10, 15, 21]];
    let mut all = data.to_vec();
    all.push(0x80);
    while all.len() % 64 != 56 {
        all.push(0);
    }
    all.extend_from_slice(&(data.len() as u64 * 8).to_le_bytes());
    let mut h = [0x6745_2301_u32, 0xefcd_ab89, 0x98ba_dcfe, 0x1032_5476];
    for block in all.chunks(64) {
        let m: Vec<u32> = block.chunks(4).map(|w| u32::from_le_bytes(w.try_into().unwrap())).collect();
        let [mut a, mut b, mut c, mut d] = h;
        for i in 0..64 {
            let (f, g) = match i / 16 {
                0 => ((b & c) | (!b & d), i),
                1 => ((d & b) | (!d & c), (5 * i + 1) % 16),
                2 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | !d), 7 * i % 16),
            };
            let k = (((i + 1) as f64).sin().abs() * 4_294_967_296.0) as u32;
            let f = f.wrapping_add(a).wrapping_add(k).wrapping_add(m[g]);
            (a, d, c) = (d, c, b);
            b = b.wrapping_add(f.rotate_left(TURNS[i / 16][i % 4]));
        }
        for (h, x) in h.iter_mut().zip([a, b, c, d]) {
            *h = h.wrapping_add(x);
        }
    }
    let out: Vec<u8> = h.iter().flat_map(|x| x.to_le_bytes()).collect();
    out.try_into().unwrap()
}

fn rc4(key: &[u8], data: &[u8]) -> Vec<u8> {
    let mut s: Vec<u8> = (0..=255).collect();
    let mut j = 0usize;
    for i in 0..256 {
        j = (j + usize::from(s[i]) + usize::from(key[i % key.len()])) % 256;
        s.swap(i, j);
    }
    let (mut i, mut j) = (0usize, 0usize);
    data.iter()
        .map(|b| {
            i = (i + 1) % 256;
            j = (j + usize::from(s[i])) % 256;
            s.swap(i, j);
            b ^ s[(usize::from(s[i]) + usize::from(s[j])) % 256]
        })
        .collect()
}

#[test]
fn the_test_ciphers() {
    let hex = |b: &[u8]| b.iter().map(|b| format!("{b:02x}")).collect::<String>();
    assert_eq!(hex(&md5(b"")), "d41d8cd98f00b204e9800998ecf8427e");
    assert_eq!(hex(&md5(b"12345678901234567890123456789012345678901234567890123456789012345678901234567890")), "57edf4a22be3c955ac49da2e2107b67a");
    assert_eq!(hex(&rc4(b"Key", b"Plaintext")), "bbf316e8d940af0ad3");
}

/// What opens a file that asks no password (ISO 32000, 7.6.4.3), in the encryption of revision 2.
const PAD: [u8; 32] = *b"\x28\xBF\x4E\x5E\x4E\x75\x8A\x41\x64\x00\x4E\x56\xFF\xFA\x01\x08\x2E\x2E\x00\xB6\xD0\x68\x3E\x80\x2F\x0C\xA9\xFE\x64\x53\x69\x7A";

fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02X}")).collect()
}

/// Where the /Encrypt of a file is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Encrypt {
    /// In the trailer itself.
    Inside,
    /// An object of its own, as most programs write it.
    Apart,
}

/// `objects` encrypted by an owner whose password nobody needs to open them (RC4 of revision 2; /O
/// and /ID made up): each written by itself, or, `packed`, all but the streams together in one, as
/// programs do today.
pub(crate) fn locked(objects: &[String], packed: bool, at: Encrypt) -> Vec<u8> {
    let (o, id) = ([0x11; 32], [0x22; 16]);
    let key = &md5(&[&PAD[..], &o, &(-4i32).to_le_bytes(), &id].concat())[..5];
    let seal = |n: usize, data: &[u8]| rc4(&md5(&[key, &(n as u32).to_le_bytes()[..3], &[0, 0]].concat())[..10], data);
    let mut pdf = b"%PDF-1.5\n".to_vec();
    // Kind, place and index of each object, as a table that is a stream has them.
    let mut rows = vec![(0, 0, 0)];
    let write = |pdf: &mut Vec<u8>, n: usize, parts: &[&[u8]]| {
        let at = pdf.len();
        pdf.extend_from_slice(format!("{n} 0 obj\n").as_bytes());
        parts.iter().for_each(|p| pdf.extend_from_slice(p));
        pdf.extend_from_slice(b"\nendobj\n");
        (1, at, 0)
    };
    let holder = objects.len() + 1;
    let (mut heads, mut bodies, mut inside) = (String::new(), String::new(), 0);
    for (i, object) in objects.iter().enumerate() {
        let n = i + 1;
        rows.push(if let Some((dict, data)) = object.split_once("\nstream\n") {
            let data = seal(n, data.strip_suffix("\nendstream").unwrap().as_bytes());
            write(&mut pdf, n, &[dict.as_bytes(), b"\nstream\n", &data, b"\nendstream"])
        } else if packed {
            heads += &format!("{n} {} ", bodies.len());
            bodies += &format!("{object}\n");
            inside += 1;
            (2, holder, inside - 1)
        } else {
            // The texts of these files are all in brackets, with none inside.
            let sealed = object.split('(').enumerate().map(|(i, part)| match part.split_once(')') {
                Some((text, rest)) if i > 0 => format!("<{}>{rest}", hex(&seal(n, text.as_bytes()))),
                _ => part.to_string(),
            });
            write(&mut pdf, n, &[sealed.collect::<String>().as_bytes()])
        });
    }
    if packed {
        let data = seal(holder, format!("{heads}{bodies}").as_bytes());
        let dict = format!("<< /Type /ObjStm /N {inside} /First {} /Length {} >>\nstream\n", heads.len(), data.len());
        rows.push(write(&mut pdf, holder, &[dict.as_bytes(), &data, b"\nendstream"]));
    }
    let mut encrypt = format!("<< /Filter /Standard /V 1 /R 2 /P -4 /O <{}> /U <{}> >>", hex(&o), hex(&rc4(key, &PAD)));
    if at == Encrypt::Apart {
        let n = rows.len();
        rows.push(write(&mut pdf, n, &[encrypt.as_bytes()]));
        encrypt = format!("{n} 0 R");
    }
    let (size, xref) = (rows.len(), pdf.len());
    let trailer = format!("/Root 1 0 R /ID [<{0}> <{0}>] /Encrypt {encrypt}", hex(&id));
    if packed {
        rows.push((1, xref, 0));
        let table: Vec<u8> = rows.iter().flat_map(|(kind, at, i)| [*kind, (at >> 16) as u8, (at >> 8) as u8, *at as u8, *i as u8]).collect();
        let dict = format!("<< /Type /XRef /W [1 3 1] /Size {} {trailer} /Length {} >>\nstream\n", size + 1, table.len());
        write(&mut pdf, size, &[dict.as_bytes(), &table, b"\nendstream"]);
    } else {
        pdf.extend_from_slice(format!("xref\n0 {size}\n0000000000 65535 f \n").as_bytes());
        rows[1..].iter().for_each(|(_, at, _)| pdf.extend_from_slice(format!("{at:010} 00000 n \n").as_bytes()));
        pdf.extend_from_slice(format!("trailer\n<< /Size {size} {trailer} >>\n").as_bytes());
    }
    pdf.extend_from_slice(format!("startxref\n{xref}\n%%EOF\n").as_bytes());
    pdf
}

/// Three pages, and an object nothing leads to, the last of the file.
pub(crate) fn three_and_one_more() -> Vec<String> {
    let page = |i: usize| format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] /Resources << /Font << /F 9 0 R >> >> /Contents {} 0 R >>", 6 + i);
    let mut all = vec!["<< /Type /Catalog /Pages 2 0 R >>".to_string(), "<< /Type /Pages /Kids [3 0 R 4 0 R 5 0 R] /Count 3 >>".into()];
    all.extend((0..3).map(page));
    all.extend(["ALPHA", "BRAVO", "CHARLIE"].map(shown));
    all.extend(["<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into(), "<< /Unused true >>".into()]);
    all
}

fn encrypted(pages: &Pages, pdf: &[u8]) -> bool {
    let doc = pages.pdfium.unwrap().load_pdf_from_byte_slice(pdf, None).unwrap();
    doc.permissions().security_handler_revision().is_ok_and(|r| r != pdfium_render::prelude::PdfSecurityHandlerRevision::Unprotected)
}

/// An encrypted file can be read once it is written anew, and is encrypted still, wherever its
/// /Encrypt is and whether its last object is one PDFium leaves out: turned, moved, a page out.
#[test]
#[ignore = "needs PDFium: EYECANSEE_PDFIUM_DIR=<folder of libpdfium.so>"]
fn an_encrypted_file_can_be_read_written_anew() {
    let mut pages = engine();
    let words = ["ALPHA", "BRAVO", "CHARLIE"];
    let mut wrong = Vec::new();
    for (packed, at) in [(false, Encrypt::Inside), (false, Encrypt::Apart), (true, Encrypt::Inside), (true, Encrypt::Apart)] {
        give(&mut pages, "a.pdf", &locked(&three_and_one_more(), packed, at));
        assert_eq!(texts(&mut pages, "a.pdf"), words, "{packed}, {at:?}");
        for (plan, order) in [("0r1 1-2", vec![0, 1, 2]), ("2 0-1", vec![2, 0, 1]), ("0 2", vec![0, 2]), ("2r1 0", vec![2, 0]), ("1", vec![1])] {
            let Answer::Pdf { bytes, .. } = rebuild(&mut pages, "a.pdf", 3, plan) else { panic!("{packed}, {at:?}, {plan}: {:?}", rebuild(&mut pages, "a.pdf", 3, plan)) };
            give(&mut pages, "new.pdf", &bytes);
            let read = texts(&mut pages, "new.pdf");
            if read != order.iter().map(|i| words[*i]).collect::<Vec<_>>() || !encrypted(&pages, &bytes) {
                wrong.push(format!("packed {packed}, {at:?}, {plan}: {read:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// A new file that cannot be read is not given: here the end of the original is broken too, and its
/// /Encrypt cannot be put apart before PDFium writes it.
#[test]
#[ignore = "needs PDFium: EYECANSEE_PDFIUM_DIR=<folder of libpdfium.so>"]
fn a_new_file_that_cannot_be_read_is_refused() {
    let mut pages = engine();
    let pdf = locked(&three_and_one_more(), false, Encrypt::Inside);
    let end = pdf.windows(9).rposition(|w| w == b"startxref").unwrap();
    give(&mut pages, "a.pdf", &[&pdf[..end], b"startxref\n5\n%%EOF\n"].concat());
    assert_eq!(texts(&mut pages, "a.pdf"), ["ALPHA", "BRAVO", "CHARLIE"]);
    let a = rebuild(&mut pages, "a.pdf", 3, "0 2");
    assert!(matches!(&a, Answer::Error(Code::Write, why) if why == "the new file cannot be read"), "given for good");
    assert_eq!(pages.count(Path::new("a.pdf")), Answer::Pages(3));
}

/// Encrypted files whose pages are as odd as files have them are written anew, none taken for one
/// that cannot be read: blank, with no contents at all or with contents that are not there, turned,
/// with a comment and a field, taking its fonts from its group, and one the file lists twice.
#[test]
#[ignore = "needs PDFium: EYECANSEE_PDFIUM_DIR=<folder of libpdfium.so>"]
fn odd_pages_of_an_encrypted_file_are_not_refused() {
    let mut pages = engine();
    let page = |more: &str| format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] {more} >>");
    let note = "<< /Type /Annot /Subtype /Text /Rect [0 0 20 20] /Contents (Made up) >>";
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [10 0 R] >> >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R 4 0 R 5 0 R 6 0 R 7 0 R 8 0 R 7 0 R] /Count 7 /Resources << /Font << /F 9 0 R >> >> >>".into(),
        page(""),
        page("/Contents 11 0 R"),
        page("/Contents 99 0 R"),
        page(&format!("/Contents 12 0 R /Annots [{note} 10 0 R]")),
        page("/Contents 13 0 R /Rotate 90"),
        page("/Contents [12 0 R 13 0 R]"),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into(),
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (Made) /V (Up) /Rect [0 0 50 20] /P 6 0 R >>".into(),
        "<< /Length 0 >>\nstream\n\nendstream".into(),
        shown("ALPHA"),
        shown("BRAVO"),
    ];
    for (packed, at) in [(false, Encrypt::Inside), (true, Encrypt::Apart)] {
        give(&mut pages, "a.pdf", &locked(&objects, packed, at));
        for (plan, n) in [("0-6", 7), ("0-6r1", 7), ("1-6", 6), ("0-2", 3), ("6 0-5", 7), ("3-5", 3), ("4 6", 2), ("5r2 3 0", 3), ("2", 1)] {
            let a = rebuild(&mut pages, "a.pdf", 7, plan);
            assert!(matches!(a, Answer::Pdf { pages, .. } if pages == n), "{packed}, {plan}: {}", if let Answer::Error(_, why) = a { why } else { "other pages".into() });
        }
    }
}
