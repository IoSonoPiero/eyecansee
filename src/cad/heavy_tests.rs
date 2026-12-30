//! Drawings made up to take the memory or never end, and the plain ones beside them that still
//! open (audit 0.80.0). Every file, font and name here is invented; none asks for more than some
//! hundred megabytes when the defect is there.

use super::{Drawing, Item, read, read_with};
use crate::model_limit::{DRAWING_ENTITIES, too_many};
use crate::test_alloc::peak;

/// N55.4: one U+FFFE or U+FFFF in a text, not allowed in XML, left the whole drawing not drawn.
#[test]
fn n55_4_a_text_with_characters_not_of_xml() {
    for c in ['\u{FFFE}', '\u{FFFF}'] {
        let d = read(dxf("", &format!("0\nTEXT\n8\n0\n10\n0\n20\n0\n30\n0\n40\n10\n1\nA\\U+{:04X}B\n", c as u32), "").as_bytes(), "a.dxf").unwrap();
        assert!(d.items.iter().any(|i| matches!(i, Item::Text { text, .. } if text.contains(c))), "the text read with it");
        let drawn = crate::decode::cad_render(&d, 100, None).map(|_| ());
        assert_eq!(drawn, Ok(()), "U+{:04X}", c as u32);
    }
}

fn section(name: &str, body: &str) -> String {
    format!("0\nSECTION\n2\n{name}\n{body}0\nENDSEC\n")
}

const LINE: &str = "0\nLINE\n8\n0\n10\n0\n20\n0\n30\n0\n11\n100\n21\n50\n31\n0\n";

/// A DXF with a line, the sections `before` it, more `entities` and the `objects`.
fn dxf(before: &str, entities: &str, objects: &str) -> String {
    format!("{before}{}{}0\nEOF\n", section("ENTITIES", &format!("{LINE}{entities}")), section("OBJECTS", objects))
}

/// A DXF whose block K holds `inside`, placed as an array of `cols` × `rows`.
fn repeated(tables: &str, inside: &str, cols: u32, rows: u32) -> String {
    let block = section("BLOCKS", &format!("0\nBLOCK\n8\n0\n2\nK\n70\n0\n10\n0\n20\n0\n30\n0\n{inside}0\nENDBLK\n8\n0\n"));
    dxf(&format!("{tables}{block}"), &format!("0\nINSERT\n8\n0\n2\nK\n10\n0\n20\n0\n30\n0\n70\n{cols}\n71\n{rows}\n44\n2\n45\n2\n"), "")
}

/// Bytes of the texts and of the dashes the drawing keeps.
fn kept(d: &Drawing) -> usize {
    d.items.iter().map(|i| match i {
        Item::Text { text, .. } => text.len(),
        Item::Line { stroke, .. } => size_of_val(&stroke.dash[..]),
        Item::Image { .. } => 0,
    }).sum()
}

/// A font "AutoCAD-86 bigfont 1.0" of `shapes` characters, all with the same definition of `len`
/// bytes in the file.
pub(crate) fn font(shapes: u16, len: u16) -> Vec<u8> {
    let mut out = b"AutoCAD-86 bigfont 1.0\r\n\x1a".to_vec();
    for v in [8, shapes, 0] {
        out.extend(v.to_le_bytes());
    }
    let zone = (out.len() + usize::from(shapes) * 8) as u32;
    for code in 0..shapes {
        out.extend(code.to_le_bytes());
        out.extend(len.to_le_bytes());
        out.extend(zone.to_le_bytes());
    }
    // No name, 10 above, 2 below; then "pen down", which draws nothing.
    let mut shape = vec![0, 10, 2, 0, 0];
    shape.resize(usize::from(len), 1);
    out.extend(shape);
    out
}

/// A DXF with a text style for each of the font files.
pub(crate) fn styled(files: &[String]) -> String {
    let styles: String = files.iter().enumerate().map(|(i, f)| format!("0\nSTYLE\n2\nS{i}\n70\n0\n40\n0\n41\n1\n50\n0\n71\n0\n42\n1\n3\n{f}\n")).collect();
    dxf(&section("TABLES", &format!("0\nTABLE\n2\nSTYLE\n70\n{}\n{styles}0\nENDTAB\n", files.len())), "", "")
}

/// C30b.2, C30b.d5: a record says how many elements follow it and holds none. The library made
/// them all, also some for each of others: refused, or read without making them.
#[test]
fn c30b_2_counts_beyond_what_the_file_holds() {
    let object = |record: &str, class: &str, pairs: &str| dxf("", "", &format!("0\n{record}\n5\nAB\n330\n0\n100\n{class}\n{pairs}"));
    let entity = |pairs: &str| dxf("", pairs, "");
    let hatch = "0\nHATCH\n8\n0\n2\nMADEUP\n70\n0\n91\n0\n";
    let cases = [
        ("points of a line style", object("LSPOINTCOMPONENT", "AcDbLSPointComponent", "93\n1000000\n")),
        ("strokes of a line style", object("LSSTROKEPATTERNCOMPONENT", "AcDbLSStrokePatternComponent", "93\n1000000\n")),
        ("rows of every column", object("DATATABLE", "AcDbDataTable", &format!("70\n0\n90\n20\n91\n100000\n1\nT\n{}", "92\n1\n2\nmade up\n".repeat(20)))),
        ("entries of every manager", object("CONTEXTDATAMANAGER", "AcDbContextDataManager", &format!("340\n0\n90\n20\n{}", "91\n100000\n".repeat(20)))),
        ("rows of a table", entity("0\nACAD_TABLE\n8\n0\n100\nAcDbTable\n91\n1000000\n92\n1\n142\n5\n")),
        ("lines of a pattern", entity(&format!("{hatch}{}", "78\n32767\n".repeat(20)))),
    ];
    for (what, file) in cases {
        let (r, held) = peak(|| read(file.as_bytes(), "a.dxf"));
        assert!(r.is_err() || held < 8 << 20, "{what}: {} MB for a file of {} bytes", held >> 20, file.len());
        // Written with the escapes that the library undoes: the same.
        let hidden = file.replace("1000000", "\\U+0031000000").replace("100000\n", "\\U+003100000\n").replace("32767", "\\U+00332767");
        let (r, held) = peak(|| read(hidden.as_bytes(), "a.dxf"));
        assert!(r.is_err() || held < 8 << 20, "{what}, with escapes: {} MB", held >> 20);
    }
    assert!(read(entity(&format!("{hatch}78\n1\n53\n0\n43\n0\n44\n0\n45\n0\n46\n1\n79\n0\n")).as_bytes(), "a.dxf").is_ok());
}

/// C30b.3: a text, and the dashes of a line, counted as two points however long: 2500 places of a
/// text of 1000 letters, or of a line with 500 dashes, kept megabytes for 5000 points.
#[test]
fn c30b_3_long_texts_and_dashes_are_counted() {
    let text = format!("0\nTEXT\n8\n0\n10\n0\n20\n0\n30\n0\n40\n1\n1\n{}\n", "x".repeat(1000));
    let dashes: String = (0..500).map(|i| format!("49\n{}\n74\n0\n", 1 - i % 2 * 2)).collect();
    let types = section("TABLES", &format!("0\nTABLE\n2\nLTYPE\n70\n1\n0\nLTYPE\n2\nMANY\n70\n0\n3\nmade up\n72\n65\n73\n500\n40\n500\n{dashes}0\nENDTAB\n"));
    let line = LINE.replace("8\n0\n", "8\n0\n6\nMANY\n");
    for (what, file) in [("texts", repeated("", &text, 50, 50)), ("dashes", repeated(&types, &line, 50, 50))] {
        let d = read(file.as_bytes(), "a.dxf").unwrap();
        assert!(d.items.len() > 2500 && kept(&d) > 2_000_000, "{what}: {} items, {} bytes", d.items.len(), kept(&d));
        assert!(kept(&d) <= 32 * d.points, "{what}: {} bytes kept for {} points", kept(&d), d.points);
    }
}

/// C30b.4, C30.d2: entities that draw nothing, each long to go through, counted as one however long.
#[test]
fn c30b_4_work_that_draws_nothing_is_counted() {
    let vertices: String = (0..200).map(|i| format!("11\n{i}\n21\n0\n31\n0\n12\n1\n22\n0\n32\n0\n13\n0\n23\n1\n33\n0\n{}", "74\n0\n75\n0\n".repeat(200))).collect();
    let mline = format!("0\nMLINE\n8\n0\n2\nSTANDARD\n40\n1\n70\n0\n71\n0\n72\n200\n73\n200\n10\n0\n20\n0\n30\n0\n{vertices}");
    let spaces = format!("0\nTEXT\n8\n0\n10\n0\n20\n0\n30\n0\n40\n1\n1\n%%u{}%%u\n", " ".repeat(200_000));
    for (what, inside) in [("multiline", mline), ("text of spaces", spaces)] {
        assert_eq!(read(repeated("", &inside, 50, 50).as_bytes(), "a.dxf").map(|d| d.items.len()), Err(too_many(DRAWING_ENTITIES, super::MAX_POINTS)), "{what}");
        assert!(read(repeated("", &inside, 1, 1).as_bytes(), "a.dxf").is_ok(), "{what}, once");
    }
}

/// C30.1: every character of a font kept a copy of its definition, and many may share one zone of
/// the file: 1000 characters of a font of 68 KB took 60 MB.
#[test]
fn c30_1_a_font_takes_the_memory_of_its_file() {
    let (file, font) = (styled(&["big.shx".into()]), font(1000, 60_000));
    let (r, held) = peak(|| read_with(file.as_bytes(), "a.dxf", &|n| (n == "big.shx").then(|| font.clone())).map(|d| d.items.len()));
    assert_eq!(r, Ok(1));
    assert!(held < 2 << 20, "{} KB held for a font of {} KB", held >> 10, font.len() >> 10);
}

/// C30.1: one font named in many ways was read, and kept, once for each.
#[test]
fn c30_1_one_font_named_in_many_ways_read_once() {
    let mut names: Vec<String> = ["a.shx", "./a.shx", "A.SHX", "a"].map(String::from).into();
    names.extend((0..20).map(|i| format!("made-up-{i}/a.shx")));
    let (font, reads) = (font(10, 100), std::cell::Cell::new(0));
    let next = |n: &str| {
        let found = ["a.shx", "./a.shx", "A.SHX"].contains(&n);
        reads.set(reads.get() + usize::from(found));
        found.then(|| font.clone())
    };
    read_with(styled(&names).as_bytes(), "a.dxf", &next).unwrap();
    assert_eq!(reads.get(), 1, "reads of one font");
}

/// N55.d6: each font not found is looked for under six names, for as many styles as a file has.
#[test]
fn n55_d6_at_most_256_fonts_looked_for() {
    let asked = std::cell::Cell::new(0);
    let next = |_: &str| {
        asked.set(asked.get() + 1);
        None
    };
    let names: Vec<String> = (0..300).map(|i| format!("made-up-{i}.shx")).collect();
    read_with(styled(&names).as_bytes(), "a.dxf", &next).unwrap();
    assert!(asked.get() <= 256 * 6, "{} files asked for", asked.get());
}

/// Images and frames of the drawing.
fn drawn(d: &Drawing) -> (usize, usize) {
    let images = d.items.iter().filter(|i| matches!(i, Item::Image { .. })).count();
    (images, d.items.len() - images)
}

/// N24.1: a "picture" that is another drawing or a model was read and drawn in its turn, with the
/// files next to it: it is not even asked for, its frame is drawn.
#[test]
fn n24_1_a_model_is_not_a_picture() {
    let file = crate::cad_image::tests::sheets_placing(&["other.dxf", "made-up.STL"], &[]);
    let asked = std::cell::RefCell::new(Vec::new());
    let next = |n: &str| {
        asked.borrow_mut().push(n.to_string());
        Some(dxf("", "", "").into_bytes())
    };
    let d = read_with(&file, "a.dxf", &next).unwrap();
    asked.borrow_mut().retain(|n| !n.to_lowercase().ends_with(".shx"));
    assert_eq!((drawn(&d), asked.into_inner()), ((0, 2), Vec::new()));
}

/// N24.2: one picture named in many ways was read and decoded, and kept, once for each.
#[test]
fn n24_2_one_picture_named_in_many_ways_read_once() {
    let names = ["logo.png", "./logo.png", "LOGO.png", ".\\logo.png", "C:\\made-up\\logo.png"];
    let mut png = Vec::new();
    image::RgbaImage::new(2, 2).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    let reads = std::cell::Cell::new(0);
    let next = |n: &str| {
        let found = n.to_lowercase().ends_with("logo.png");
        reads.set(reads.get() + usize::from(found));
        found.then(|| png.clone())
    };
    let d = read_with(&crate::cad_image::tests::sheets_placing(&names, &[]), "a.dxf", &next).unwrap();
    assert_eq!((drawn(&d), reads.get()), ((5, 0), 1), "pictures drawn, and reads of the one file");
}
