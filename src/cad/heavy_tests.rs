//! Drawings made up to take the memory or never end, and the plain ones beside them that still
//! open (audit 0.80.0). Every file, font and name here is invented; none asks for more than some
//! hundred megabytes when the defect is there.

use super::{Drawing, Item, read, read_with};
use crate::model_limit::{DRAWING_ENTITIES, too_many};
use crate::test_alloc::peak;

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
