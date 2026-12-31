//! Every file here is made up; what the counts of a file ask for is only counted, never made.

use acadrust::DwgReader;

use super::*;

fn missing(bytes: &[u8]) -> i64 {
    scan(bytes).missing
}

/// A DXF with one record: its name, then its pairs.
fn record(name: &str, pairs: &str) -> String {
    format!("0\nSECTION\n2\nOBJECTS\n0\n{name}\n5\nAB\n{pairs}0\nENDSEC\n0\nEOF\n")
}

/// The same DXF, binary, with codes of two bytes.
fn binary(text: &str) -> Vec<u8> {
    let mut out = SENTINEL.to_vec();
    for (code, value) in Pairs::new(text.as_bytes()) {
        out.extend((code as i16).to_le_bytes());
        let n = || std::str::from_utf8(&value).unwrap().trim().parse::<i64>().unwrap();
        match GroupCodeValueType::from_raw_code(code) {
            GroupCodeValueType::Double => out.extend(1f64.to_le_bytes()),
            GroupCodeValueType::Int16 | GroupCodeValueType::Byte => out.extend((n() as i16).to_le_bytes()),
            GroupCodeValueType::Int32 => out.extend((n() as i32).to_le_bytes()),
            GroupCodeValueType::Int64 => out.extend(n().to_le_bytes()),
            GroupCodeValueType::Bool => out.push(n() as u8),
            GroupCodeValueType::BinaryData => out.extend([&[value.len() as u8][..], &value].concat()),
            _ => out.extend([&value[..], b"\0"].concat()),
        }
    }
    out
}

#[test]
fn counts_against_the_pairs_of_the_record() {
    let asked = |name: &str, pairs: &str| {
        let text = record(name, pairs);
        assert_eq!(missing(text.as_bytes()), missing(&binary(&text)), "{name}: text and binary");
        assert_eq!(missing(text.as_bytes()), missing(text.replace('\n', "\r\n").as_bytes()));
        missing(text.as_bytes())
    };
    // As many handles as declared, and none of them (the code 5 and the count are two pairs).
    assert_eq!(asked("SECTION_MANAGER", &format!("100\nAcDbSectionManager\n70\n1\n90\n50\n{}", "330\nA\n".repeat(50))), 0);
    assert_eq!(asked("SECTION_MANAGER", "100\nAcDbSectionManager\n90\n50\n"), 48);
    // The library's own cap, or the whole number where it has none.
    assert_eq!(asked("SECTION_MANAGER", "100\nAcDbSectionManager\n90\n2000000000\n"), CAP - 2);
    assert_eq!(asked("LSPOINTCOMPONENT", "100\nAcDbLSPointComponent\n93\n2000000000\n"), 2_000_000_000 - 2);
    // One inside the other: together.
    assert_eq!(asked("CONTEXTDATAMANAGER", &format!("100\nAcDbContextDataManager\n90\n5\n{}", "91\n1000\n".repeat(5))), 5000 - 7);
    // The rows of a data table are made for every column.
    assert_eq!(asked("DATATABLE", "100\nAcDbDataTable\n90\n20\n91\n1000\n"), 17 + 20_000 - 3);
    // The same code in another subclass, or in another record, is something else.
    assert_eq!(asked("SECTION_MANAGER", "100\nAcDbOther\n90\n2000000000\n"), 0);
    assert_eq!(asked("OTHER", "93\n2000000000\n"), 0);
    // A negative count is none, and so is what is not a number.
    assert_eq!(asked("SECTION_MANAGER", "100\nAcDbSectionManager\n90\n-7\n"), 0);
    // The number after flags and transparencies.
    assert_eq!(asked("SECTIONVIEWSTYLE", &format!("100\nAcDbSectionViewStyle\n{}90\n60\n", "90\n33554687\n".repeat(8))), 50);
}

/// Counts and elements read one after the other: the largest number of each part, not all of them,
/// as the names of the nodes of a constraint group are written with the same code.
#[test]
fn counts_read_in_a_row() {
    let of = |name: &str, pairs: &str| missing(record(name, pairs).as_bytes());
    let nodes: String = (0..1200).map(|n| format!("1\nMADE-UP\n90\n{n}\n90\n4\n{}", format!("90\n{n}\n").repeat(4))).collect();
    assert!(of("ACDBASSOC2DCONSTRAINTGROUP", &format!("100\nAcDbAssoc2dConstraintGroup\n90\n2\n{nodes}")) < ALLOWANCE);
    assert_eq!(of("ACDBASSOCACTION", "100\nAcDbAssocAction\n90\n1000\n90\n700\n"), 1000 - 3);
    // The most of each part.
    assert_eq!(of("ACDBASSOC2DCONSTRAINTGROUP", &format!("100\nAcDbAssoc2dConstraintGroup\n{}", "1\nMADE-UP\n90\n7\n90\n1000\n".repeat(5))), 5 * (1000 - 3) / 8);
    assert_eq!(of("ACDBPERSSUBENTMANAGER", "100\nAcDbPersSubentManager\n90\n2000000000\n"), (CAP - 2) / 8);
}

/// A code is a count only in its place: the rows of a table before its cells, the geometry of a
/// cell inside it.
#[test]
fn counts_that_are_flags_elsewhere() {
    let of = |name: &str, pairs: &str| missing(record(name, pairs).as_bytes());
    assert_eq!(of("ACAD_TABLE", "91\n1000\n171\n1\n91\n262144\n"), 1000 - 4);
    assert_eq!(of("TABLECONTENT", "92\n1000\n"), 0);
    assert_eq!(of("TABLECONTENT", "1\nTABLECELL_BEGIN\n92\n1000\n309\nTABLECELL_END\n92\n1000\n"), 1000 - 5);
}

/// The library undoes the escapes before it reads: written so, a count is as large as it can be,
/// and a name can be any.
#[test]
fn counts_written_with_escapes() {
    let of = |name: &str, pairs: &str| missing(record(name, pairs).as_bytes());
    assert!(of("LSPOINTCOMPONENT", "100\nAcDbLSPointComponent\n93\n\\U+0039999999\n") > ALLOWANCE);
    assert!(of("LSPOINTCOMPONENT", "100\nAcDbLSPoint\\U+0043omponent\n93\n9999999\n") > ALLOWANCE);
    assert!(of("H\\U+0041TCH", "93\n9999999\n") > ALLOWANCE);
    assert!(of("HATCH", "93\n^I9999999\n") > ALLOWANCE);
}

/// Codes of one byte (before AutoCAD R13), and a file cut in any place.
#[test]
fn binary_of_one_byte_codes_and_cut_files() {
    let old = [SENTINEL, b"\0HATCH\0\xff\x4e\0\x10\x27\0EOF\0"].concat();
    assert_eq!(missing(&old), 10_000 - 1);
    let whole = binary(&record("SECTION_MANAGER", "100\nAcDbSectionManager\n70\n1\n290\n1\n40\n1\n160\n5\n90\n50\n"));
    (0..whole.len()).for_each(|n| assert!(missing(&whole[..n]) <= 50));
}

/// A number too large for an `i64` is still one where the library reads a `usize`.
#[test]
fn counts_larger_than_an_i64() {
    let of = |pairs: &str| missing(record("FIELD", pairs).as_bytes());
    assert_eq!(of("93\n18446744073709551615\n"), 20_000 - 2);
    assert_eq!(of("93\n9223372036854775808\n"), 20_000 - 2);
}

/// With a code page the library takes a byte order mark away, and reads what follows as it says.
#[test]
fn names_after_a_byte_order_mark() {
    let of = |name: &str, pairs: &str| missing(record(name, pairs).as_bytes());
    assert!(of("\u{feff}HATCH", "93\n9999999\n") > ALLOWANCE);
    assert!(of("LSPOINTCOMPONENT", "100\n\u{feff}AcDbLSPointComponent\n93\n9999999\n") > ALLOWANCE);
    assert!(of("TABLECONTENT", "1\n\u{feff}TABLECELL_BEGIN\n92\n9999999\n") > ALLOWANCE);
    let wide: Vec<u8> = "HATCH".bytes().flat_map(|b| [b, 0]).collect();
    assert!(missing(&[b"0\n\xff\xfe", &wide[..], b"\n93\n9999999\n0\nEOF\n"].concat()) > ALLOWANCE);
}

/// Some readers of the library go on to the end of a group whatever comes: the start of another
/// record, which is not one then, and the first cell of a table.
#[test]
fn what_a_group_hides() {
    let of = |name: &str, pairs: &str| missing(record(name, pairs).as_bytes());
    assert!(of("HATCH", &format!("102\n{{ACAD_REACTORS\n0\nX\n102\n}}\n{}", "78\n32767\n".repeat(20))) > ALLOWANCE);
    assert!(of("ACAD_TABLE", "102\n{MADE-UP\n171\n1\n102\n}\n91\n9999999\n") > ALLOWANCE);
    // What starts in it is read too, by the readers that know no groups; and a group may have
    // another end, in real drawings.
    assert!(of("OTHER", "102\n{MADE-UP\n0\nHATCH\n93\n9999999\n") > ALLOWANCE);
    assert!(of("ACAD_TABLE", "171\n1\n102\n{MADE-UP\n0\nTABLE\n91\n9999999\n") > ALLOWANCE);
    assert_eq!(of("OTHER", "102\n{MADE-UP\n280\n1\n102\nMADE-UP}\n0\nHATCH\n98\n1\n10\n0\n20\n0\n"), 0);
    // A group as programs write it, and a code 102 that opens none.
    assert_eq!(of("HATCH", "102\n{ACAD_REACTORS\n330\nA\n102\n}\n98\n2\n10\n0\n20\n0\n10\n1\n20\n1\n"), 0);
    assert_eq!(of("OTHER", "102\nMADE-UP\n"), 0);
}

/// What is inside a cell of a table (its format, its data) has readers of its own, which take the
/// end of the cell too: the cell goes on.
#[test]
fn the_end_of_a_cell_hidden_in_it() {
    let of = |pairs: &str| missing(record("TABLECONTENT", &format!("100\nAcDbLinkedTableData\n301\nROW\n1\nLINKEDTABLEDATAROW_BEGIN\n300\nCELL\n1\nTABLECELL_BEGIN\n{pairs}92\n2000000000\n")).as_bytes());
    assert_eq!(of("309\nTABLECELL_END\n"), 0);
    assert!(of("1\nTABLEFORMAT_BEGIN\n309\nTABLECELL_END\n309\nTABLEFORMAT_END\n") > ALLOWANCE);
    assert!(of("1\nTABLE\\U+0046ORMAT_BEGIN\n309\nTABLECELL_END\n309\nTABLEFORMAT_END\n") > ALLOWANCE);
    assert!(of("1\nLINKEDTABLEDATACELL_BEGIN\n301\nCUSTOMDATA\n309\nTABLECELL_END\n309\nDATAMAP_END\n309\nLINKEDTABLEDATACELL_END\n") > ALLOWANCE);
    assert!(of("1\nLINKEDTABLEDATACELL_BEGIN\n302\nCONTENT\n309\nTABLECELL_END\n309\nFORMATTEDCELLCONTENT_END\n309\nLINKEDTABLEDATACELL_END\n") > ALLOWANCE);
}

/// The dashes of a line type are the one count that the library does not take as none when
/// negative: it asks for more than there can be, and falls.
#[test]
fn a_negative_count_of_dashes() {
    let of = |pairs: &str| missing(record("LTYPE", pairs).as_bytes());
    assert!(of("73\n-1\n") > ALLOWANCE);
    assert_eq!(of("73\n2\n40\n1\n49\n1\n49\n-1\n"), 0);
}

/// Where the elements are matrices or parameters they weigh as everywhere else: an eighth of them
/// all would still be half a GB.
#[test]
fn only_numbers_weigh_less() {
    let of = |class: &str| missing(record("MADE_UP", &format!("100\n{class}\n90\n1000\n")).as_bytes());
    assert_eq!(of("AcDbAssocArrayCommonParameters"), 1000 - 2);
    assert_eq!(of("AcDbAssoc2dConstraintGroup"), (1000 - 2) / 8);
}

/// A count listed twice would be counted twice.
#[test]
fn every_count_is_listed_once() {
    for (i, a) in COUNTS.iter().enumerate() {
        assert!(!COUNTS[..i].iter().any(|b| a.0.eq_ignore_ascii_case(b.0) && a.1 == b.1), "{a:?}");
    }
}

/// The list of the counts was taken from the source of this version of the library: with another,
/// look again at its loops over a number of the file (`for _ in 0..`, `(0..n).map`, `(1..n)`,
/// `while … < n`, `with_capacity`, `reserve`) in `src/io/dxf/reader`, the folder `section_reader/`
/// in it too, and at its loops that do not stop at a code 0, then write the new number here.
#[test]
fn the_counts_are_those_of_this_library() {
    let mut lock = include_str!("../../Cargo.lock").lines().skip_while(|l| *l != "name = \"acadrust\"");
    assert_eq!(lock.nth(1), Some("version = \"0.6.9\""));
}

/// E.22: for each parameter the library looks for the next in all that is left of the record.
#[test]
fn e_22_parameters_without_an_end() {
    let file = |class: &str, n: usize| record("MADE_UP", &format!("100\n{class}\n90\n1\n{}", "90\n1\n40\n0\n1\nMADE-UP\n".repeat(n)));
    let of = |class: &str, n: usize| scan(file(class, n).as_bytes()).steps;
    assert_eq!(of("AcDbAssocParamBasedActionBody", 3), 3 * (2 + 3 * 3));
    assert!([3, 10_000].map(|n| counts_fit(file("AcDbAssocAction", n).as_bytes(), 1 << 40)) == [true, false]);
    // The nodes of a group are not read so.
    assert_eq!(of("AcDbAssoc2dConstraintGroup", 10_000), 0);
}

/// E.23: the shapes inside a surface are read as those of a DWG, with counts up to their bits.
#[test]
fn e_23_shapes_inside_a_dxf() {
    let shape = format!("92\n77\n93\n8000\n{}", format!("310\n{}\n", "00".repeat(100)).repeat(10));
    for name in ["EXTRUDEDSURFACE", "ACSH_SWEEP_CLASS", "XRECORD"] {
        let text = record(name, &shape);
        assert_eq!((scan(text.as_bytes()).bodies, scan(&binary(&text)).bodies), (1000, 2000), "{name}");
        assert_eq!([1 << 20, 1 << 30].map(|ram| counts_fit(text.as_bytes(), ram)), [false, true], "{name}");
    }
    // Pictures and other data are only bytes.
    assert_eq!([record("OLE2FRAME", &shape), record("XRECORD", &shape.replace("92\n77\n", ""))].map(|t| scan(t.as_bytes()).bodies), [0, 0]);
}

/// Every DWG and DXF under `EYECANSEE_CAD` still opens: the DXF as they are, the DWG within what
/// they may unpack to, and written as DXF.
#[test]
#[ignore = "drawings of your own: EYECANSEE_CAD"]
fn counts_live() {
    let mut folders = vec![std::path::PathBuf::from(std::env::var("EYECANSEE_CAD").expect("EYECANSEE_CAD: a folder of drawings"))];
    let (mut seen, mut refused) = (0, Vec::new());
    while let Some(folder) = folders.pop() {
        for path in std::fs::read_dir(folder).unwrap().map(|e| e.unwrap().path()) {
            let name = path.to_string_lossy().to_lowercase();
            if path.is_dir() {
                folders.push(path);
            } else if name.ends_with(".dxf") || name.ends_with(".dwg") {
                let bytes = std::fs::read(&path).unwrap();
                let plain = if name.ends_with(".dwg") { DwgReader::from_stream(Cursor::new(&bytes)).read() } else { DxfReader::from_reader(Cursor::new(bytes.clone())).and_then(|r| r.read()) };
                // A DWG before R13 is refused by its version (E.43).
                let Ok(doc) = plain else { continue };
                if matches!(document(&bytes, &name), Err(DxfError::UnsupportedVersion(_))) {
                    continue;
                }
                let dxf = if name.ends_with(".dwg") { acadrust::DxfWriter::new(&doc).write_to_vec().unwrap_or_default() } else { bytes.clone() };
                let t = std::time::Instant::now();
                let Found { missing, steps, bodies } = scan(&dxf);
                println!("{missing:>8} missing, {steps} steps, {bodies} bytes of shapes, {} KB in {:.1?}: {}", dxf.len() >> 10, t.elapsed(), path.display());
                seen += 1;
                if !counts_fit(&dxf, 8 << 30) || document(&bytes, &name).is_err() {
                    refused.push(path);
                }
            }
        }
    }
    println!("{seen} drawings, {} refused", refused.len());
    assert!(seen > 0 && refused.is_empty(), "{refused:?}");
}
