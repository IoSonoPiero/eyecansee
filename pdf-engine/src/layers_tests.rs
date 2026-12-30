//! The layers of PDFs made here (PDF38): read in the order the file gives, with titles, locks,
//! groups and the state each starts in; the file written again with some hidden, its last section
//! a table or a stream; an encrypted file not changed.

use super::*;

/// The objects of a PDF with three layers: a red square in "Base", a blue one in "È o" (off), and
/// "Print", off for the screen by its own view state, locked, under a title; "È o" and "Print"
/// in a group of which one at a time is on; "Unlisted", off and not in the list.
fn objects() -> Vec<String> {
    let content = "/OC /A BDC 1 0 0 rg 0 0 100 100 re f EMC /OC /B BDC 0 0 1 rg 0 0 50 50 re f EMC";
    vec![
        "<< /Type /Catalog /Pages 2 0 R /Lang (en) /OCProperties << /OCGs [5 0 R 6 0 R 7 0 R 8 0 R] /D << /Order [5 0 R [6 0 R] [(Group) 7 0 R]] /OFF [6 0 R 8 0 R] /Locked [7 0 R] /RBGroups [[6 0 R 7 0 R]] /AS [] >> >> >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /Contents 4 0 R /Resources << /Properties << /A 5 0 R /B 6 0 R /C 7 0 R >> >> >>".into(),
        format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()),
        "<< /Type /OCG /Name (Base) >>".into(),
        "<< /Type /OCG /Name <FEFF00C80020006F> >>".into(),
        "<< /Type /OCG /Name (Print) /Usage << /View << /ViewState /OFF >> >> >>".into(),
        "<< /Type /OCG /Name (Unlisted) /Usage << /View << /ViewState /OFF >> >> >>".into(),
    ]
}

/// `objects` in a file, its cross-reference a table, or a stream (`stream`).
pub(crate) fn layered(stream: bool) -> Vec<u8> {
    let objects = objects();
    let mut pdf = b"%PDF-1.5\n".to_vec();
    let mut at = Vec::new();
    for (i, o) in objects.iter().enumerate() {
        at.push(pdf.len());
        pdf.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
    }
    let xref = pdf.len();
    let n = objects.len() + 1;
    if stream {
        at.push(xref);
        let mut rows = vec![0, 0, 0, 0, 0, 0xff, 0xff];
        for o in &at {
            rows.push(1);
            rows.extend_from_slice(&(*o as u32).to_be_bytes());
            rows.extend_from_slice(&[0, 0]);
        }
        pdf.extend_from_slice(format!("{n} 0 obj\n<< /Type /XRef /W [1 4 2] /Size {} /Root 1 0 R /Length {} >>\nstream\n", n + 1, rows.len()).as_bytes());
        pdf.extend_from_slice(&rows);
        pdf.extend_from_slice(b"\nendstream\nendobj\n");
    } else {
        pdf.extend_from_slice(format!("xref\n0 {n}\n0000000000 65535 f \n").as_bytes());
        for o in at {
            pdf.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
        }
        pdf.extend_from_slice(format!("trailer\n<< /Size {n} /Root 1 0 R >>\n").as_bytes());
    }
    pdf.extend_from_slice(format!("startxref\n{xref}\n%%EOF\n").as_bytes());
    pdf
}

fn rows(l: &Layers) -> Vec<(u32, Option<u32>, bool, bool, &str)> {
    l.rows.iter().map(|r| (r.depth, r.ocg, r.on, r.locked, r.name.as_str())).collect()
}

#[test]
fn the_layers_as_the_file_orders_them() {
    for stream in [false, true] {
        let l = read(layered(stream), "");
        let want = [(0, Some(0), true, false, "Base"), (1, Some(1), false, false, "È o"), (0, None, false, false, "Group"), (1, Some(2), false, true, "Print")];
        assert_eq!(rows(&l), want, "stream {stream}");
        assert_eq!(l.groups, [vec![1, 2]]);
        assert!(l.changeable);
    }
    // No layers: nothing; not a PDF: nothing.
    assert_eq!(read(crate::tests::three_pages(), ""), Layers::default());
    assert_eq!(read(b"%PDF-1.4\nnot really".to_vec(), ""), Layers::default());
}

/// N09.1 (audit 30/12): a layer's or a title's name, made up here, is said at most 200 characters
/// long, whatever way it is written.
#[test]
fn a_long_name_is_cut() {
    let wide = "00E8".repeat(5000);
    let objects = objects().into_iter().map(|o| o.replace("(Base)", &format!("({})", "n".repeat(5000))).replace("FEFF00C80020006F", &format!("FEFF{wide}")).replace("(Group)", &format!("<EFBBBF{}>", "C3A8".repeat(5000))));
    let l = read(crate::tests::pdf_of(&objects.collect::<Vec<_>>()), "");
    let cut = |c: &str| format!("{}…", c.repeat(199));
    assert_eq!(l.rows.iter().map(|r| r.name.clone()).collect::<Vec<_>>(), [cut("n"), cut("è"), cut("è"), "Print".into()]);
}

#[test]
fn some_hidden_all_the_others_on() {
    for stream in [false, true] {
        let pdf = layered(stream);
        let changed = with_hidden(pdf.clone(), &[0]).expect("changed");
        assert!(changed.starts_with(&pdf), "the file's bytes kept");
        let l = read(changed.clone(), "");
        // "Print" on too: its own view state left out.
        let on: Vec<(&str, bool)> = l.rows.iter().filter(|r| r.ocg.is_some()).map(|r| (r.name.as_str(), r.on)).collect();
        assert_eq!(on, [("Base", false), ("È o", true), ("Print", true)], "stream {stream}");
        // The rest of /D as it was; the catalog's other keys too.
        assert_eq!(l.groups, [vec![1, 2]]);
        assert!(l.rows[3].locked);
        let t = trailer(&changed).unwrap();
        assert!(t.stream == stream && t.prev > pdf.len(), "{t:?}");
        assert!(t.keep.starts_with(b" /Root 1 0 R"));
        // The layer not in the list stays off, with its own view state.
        let p = Pdf::new(changed.clone()).unwrap();
        let f = find(&p).unwrap();
        assert!(refs(f.d.as_ref(), b"OFF").contains(&ObjRef::new(8, 0)), "stream {stream}");
        assert!(f.ocgs[3].1.contains_key(b"Usage") && !f.ocgs[2].1.contains_key(b"Usage"));
        // Again on the changed file: one more update, all on.
        let again = with_hidden(changed, &[]).unwrap();
        assert!(read(again, "").rows.iter().filter(|r| r.ocg.is_some()).all(|r| r.on));
    }
}

#[test]
fn an_encrypted_file_is_not_changed() {
    let mut pdf = b"%PDF-1.4\n".to_vec();
    let xref = pdf.len();
    pdf.extend_from_slice(b"xref\n0 1\n0000000000 65535 f \ntrailer\n<< /Size 1 /Root 1 0 R /Encrypt 2 0 R >>\nstartxref\n9\n%%EOF\n");
    assert_eq!(xref, 9);
    assert!(trailer(&pdf).is_none());
    let plain = String::from_utf8(pdf).unwrap().replace(" /Encrypt 2 0 R", "");
    assert_eq!(trailer(plain.as_bytes()).map(|t| t.size), Some(1));
}

#[test]
fn texts_of_the_file() {
    assert_eq!(text(b"\xfe\xff\x00A\x00\n\x00b\xd8\x3d\xde\x00"), "A b\u{1f600}");
    assert_eq!(text(b"\xef\xbb\xbfperch\xc3\xa9"), "perché");
    assert_eq!(text(b"caf\xe9 \x80 \xa0 \x93"), "café • € ﬁ");
    assert_eq!(text(b"  a\tb\r\n"), "a b");
}

/// PDFium draws the layers chosen: the file as it is (red, the blue square off), then "Base" off
/// and the others on (the blue square on white), for both kinds of cross-reference.
#[test]
#[ignore = "needs PDFium: EYECANSEE_PDFIUM_DIR=<folder of libpdfium.so>"]
fn pdfium_draws_the_layers_chosen() {
    let lib = std::env::var_os("EYECANSEE_PDFIUM_DIR").expect("EYECANSEE_PDFIUM_DIR");
    let mut pages = crate::pages::Pages::new(Some(std::path::Path::new(&lib)));
    let dir = std::env::temp_dir().join(format!("ecs-pdf-engine-layers-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let rgb = |a: &crate::protocol::Answer, x: u32, y: u32| match a {
        crate::protocol::Answer::Image { width, rgba, engine: "pdfium", .. } => {
            let i = (y * width + x) as usize * 4;
            [rgba[i], rgba[i + 1], rgba[i + 2]]
        }
        a => panic!("not PDFium's image: {a:?}"),
    };
    for stream in [false, true] {
        let pdf = dir.join(format!("layers-{stream}.pdf"));
        std::fs::write(&pdf, layered(stream)).unwrap();
        // 100 × 100 points at 100 pixels: the blue square at the bottom left.
        let a = pages.render(&pdf, 0, 100, None);
        assert_eq!((rgb(&a, 10, 90), rgb(&a, 90, 10)), ([255, 0, 0], [255, 0, 0]), "stream {stream}");
        let b = pages.render(&pdf, 0, 100, Some(&[0]));
        assert_eq!((rgb(&b, 10, 90), rgb(&b, 90, 10)), ([0, 0, 255], [255, 255, 255]), "stream {stream}");
        // None hidden: all on, the blue square over the red.
        let c = pages.render(&pdf, 0, 100, Some(&[]));
        assert_eq!((rgb(&c, 10, 90), rgb(&c, 90, 10)), ([0, 0, 255], [255, 0, 0]), "stream {stream}");
        // The file as it is again, kept apart.
        assert_eq!(rgb(&pages.render(&pdf, 0, 100, None), 10, 90), [255, 0, 0]);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn layer_requests_and_answers() {
    use crate::protocol::{Answer, Request, read_request, write_answer};
    let mut input: &[u8] = b"layers 5\na.pdfrender 2 300 hide 4 0 5\nb.pdfrender 2 300 hide 5\nc.pdfrender 1 2 hide x 5\nd.pdf";
    let mut next = || read_request(&mut input);
    assert_eq!(next(), Some(Ok(Request::Layers("a.pdf".into()))));
    assert_eq!(next(), Some(Ok(Request::Render { path: "b.pdf".into(), page: 2, max_side: 300, hidden: Some(vec![4, 0]) })));
    assert_eq!(next(), Some(Ok(Request::Render { path: "c.pdf".into(), page: 2, max_side: 300, hidden: Some(Vec::new()) })));
    assert_eq!(next(), Some(Err("bad number \"x\"".into())));
    let mut out = Vec::new();
    write_answer(&mut out, &Answer::Layers(read(layered(false), ""))).unwrap();
    write_answer(&mut out, &Answer::Layers(Layers::default())).unwrap();
    assert_eq!(String::from_utf8(out).unwrap(), "layers 4 1 1\n0 0 1 0 Base\n1 1 0 0 È o\n0 - 0 0 Group\n1 2 0 1 Print\n1 2\nlayers 0 0 0\n");
}

/// S.5 (audit 15/12): a list of layers that holds itself twice (made on purpose, nothing a writer
/// makes) adds no row at each step but doubled the visits at each of its 32 levels, 2^32 of them:
/// the engine stayed busy until its watchdog ended it, at every request of its layers. Now it is
/// read at once, without rows; so is a list whose two halves hold each other.
#[test]
fn a_list_of_layers_that_holds_itself_is_read_at_once() {
    for lists in [vec!["[6 0 R 6 0 R]"], vec!["[7 0 R 7 0 R 7 0 R]", "[6 0 R 6 0 R 6 0 R]"]] {
        let mut objects: Vec<String> = vec![
            "<< /Type /Catalog /Pages 2 0 R /OCProperties << /OCGs [5 0 R] /D << /Order [6 0 R] >> >> >>".into(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] >>".into(),
            "<< >>".into(),
            "<< /Type /OCG /Name (Loop) >>".into(),
        ];
        objects.extend(lists.iter().map(|l| l.to_string()));
        let pdf = crate::tests::pdf_of(&objects);
        let (done, wait) = std::sync::mpsc::channel();
        // A thread of its own: without the ceiling it would not end before the test program.
        std::thread::spawn(move || done.send(read(pdf, "")).unwrap());
        let l = wait.recv_timeout(std::time::Duration::from_secs(60)).unwrap_or_else(|_| panic!("{lists:?}: still reading after 60 s"));
        assert!(l.rows.is_empty(), "{lists:?}: {:?}", l.rows);
    }
}
