//! Every file here is made up; what a file could ask for is only counted, never made.

use super::*;

/// A DWG written by the library, of one polyline of `n` made-up vertices.
fn polyline(n: usize) -> Vec<u8> {
    use acadrust::entities::{EntityType, LwPolyline, LwVertex};
    let mut line = LwPolyline::new();
    line.vertices = (0..n).map(|i| LwVertex { location: acadrust::types::Vector2::new(i as f64 * 1.1, (i % 7) as f64 * 1.3), bulge: 0.0, start_width: 0.0, end_width: 0.0, vertex_id: 0 }).collect();
    let mut doc = CadDocument::new();
    doc.add_entity(EntityType::LwPolyline(line)).unwrap();
    acadrust::DwgWriter::write_to_vec(&doc).unwrap()
}

/// E.43: the drawings before R13 go to another reader of the library, which writes their texts as
/// they are into a DXF whose counts nobody looks at: refused by their first bytes.
#[test]
fn e_43_drawings_before_r13_are_refused() {
    for version in ["AC1006", "AC1009", "AD1009"] {
        let file = format!("{version} made up, not a drawing");
        assert!(matches!(document(file.as_bytes(), 8 << 30), Err(DxfError::UnsupportedVersion(_))), "{version}");
    }
}

/// E.23: a record of 20 KB may declare 160,000 vertices: where that could be more than half of the
/// memory the drawing is refused, and elsewhere it opens as before.
#[test]
fn e_23_a_record_that_could_take_all_the_memory() {
    let file = polyline(2000);
    let e = document(&file, 32 << 20).unwrap_err().to_string();
    assert!(e.contains("declares many more elements"), "{e}");
    let doc = document(&file, 8 << 30).unwrap();
    assert!(doc.entities().any(|e| matches!(e, acadrust::entities::EntityType::LwPolyline(p) if p.vertices.len() == 2000)));
}

/// Two bytes of the table for each place, and a record copied for each of them: many places that
/// lead to one record were hours of work.
#[test]
fn e_23_places_that_lead_to_the_same_record() {
    let named = HashMap::new();
    assert_eq!(records_need([(1000, 19); 4].into_iter(), 4000, &named), record_need(1000, OTHER));
    assert_eq!(records_need([(1000, 19); 100].into_iter(), 4000, &named), u64::MAX);
}

#[test]
fn what_a_record_may_take() {
    let named = [(500, weight_of_class("ACAD_TABLE")), (501, weight_of_class("AECC_MADE_UP")), (502, weight_of_class("MESH"))].into();
    let of = |code| records_need([(1000, code)].into_iter(), 1000, &named);
    assert_eq!([74, 77, 105, 500, 501, 502, 503].map(of), [RAW, OTHER, LARGEST, LARGEST, RAW, OTHER, RAW].map(|w| 8000 * w));
    assert_eq!((of(MLINE), records_need([(1 << 20, MLINE)].into_iter(), 1 << 20, &named)), (8000 * SEGMENTS, 32_767 * SEGMENTS));
    // The size of a record: pieces of 15 bits, the last without the sixteenth.
    assert_eq!(record(&[3, 0, 1, 2, 3]), Some(3));
    assert_eq!(record(&[9, 0, 1, 2, 3]), None);
    assert_eq!(record(&[&[1, 0x80, 1, 0][..], &[0; 0x8001]].concat()), Some(0x8001));
    assert_eq!(record(&[&[1, 0x80, 0, 0x80, 0, 0x80, 0, 0x80, 0, 0][..], &[0; 9]].concat()), Some(1));
    assert_eq!(record(&[0xff; 64]), None);
}

/// C30b.d4: a DWG of a few KB could unpack to as much as it says.
#[test]
fn a_dwg_unpacks_within_its_size() {
    assert_eq!([0, 10_000, 4 << 20].map(may_unpack), [64 << 20, 64 << 20, 256 << 20]);
}

/// The elements that the readers of the library (`src/io/dwg/dwg_stream_readers/object_reader`)
/// make by a count of the file, the largest of each kind of record: with a new version, look there
/// for new ones.
#[test]
fn the_sizes_are_those_of_this_library() {
    use acadrust::entities::{BlockAttribute, EmbeddedEntity, hatch, multileader, solid3d, table};
    use acadrust::objects;
    let largest = [size_of::<table::TableCell>(), size_of::<table::TableColumn>(), size_of::<table::CellContent>(), size_of::<EmbeddedEntity>(), size_of::<objects::AssocArrayItem>(), size_of::<objects::AssocConstraintNode>()];
    assert!(largest.iter().all(|s| *s as u64 <= LARGEST), "{largest:?}");
    let other = [size_of::<objects::FieldChildValue>(), size_of::<objects::ViewRepSketch>(), size_of::<solid3d::Wire>(), size_of::<solid3d::Silhouette>(), size_of::<objects::SectionGeometrySettings>(), size_of::<multileader::LeaderLine>(), size_of::<hatch::BoundaryEdge>(), size_of::<BlockAttribute>()];
    assert!(other.iter().all(|s| *s as u64 <= OTHER), "{other:?}");
}

/// Every DWG from R13 on under `EYECANSEE_CAD` that the library reads still opens, on a computer with 8 GB of
/// memory, and with 4: what each may take at worst, and how many times its size it unpacks to.
#[test]
#[ignore = "drawings of your own: EYECANSEE_CAD"]
fn records_live() {
    let mut folders = vec![std::path::PathBuf::from(std::env::var("EYECANSEE_CAD").expect("EYECANSEE_CAD: a folder of drawings"))];
    let (mut seen, mut refused) = (0, Vec::new());
    while let Some(folder) = folders.pop() {
        for path in std::fs::read_dir(folder).unwrap().map(|e| e.unwrap().path()) {
            if path.is_dir() {
                folders.push(path);
                continue;
            }
            if !path.to_string_lossy().to_lowercase().ends_with(".dwg") {
                continue;
            }
            let bytes = std::fs::read(&path).unwrap();
            let mut reader = DwgReader::from_stream(Cursor::new(&bytes[..]));
            if before_r13(&bytes).is_some() || reader.read().is_err() {
                continue;
            }
            let unpacked = reader.read_file_header().map_or(0, |i| i.section_descriptors.iter().map(|s| s.decompressed_size).sum());
            println!("{:>6} MiB at worst, {:.1} times, {} KB: {}", need(&mut reader, u64::MAX) >> 20, unpacked as f64 / bytes.len() as f64, bytes.len() >> 10, path.display());
            seen += 1;
            refused.extend([8u64 << 30, 4 << 30].into_iter().filter(|ram| document(&bytes, *ram).is_err()).map(|ram| (ram >> 30, path.clone())));
        }
    }
    println!("{seen} drawings, {} refused", refused.len());
    assert!(seen > 0 && refused.is_empty(), "{refused:?}");
}
