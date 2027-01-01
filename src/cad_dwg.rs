//! A DWG read with `acadrust`, within what it can take at worst.
//!
//! The library believes the counts of a record as long as they are not more than the bits left in
//! it, then makes that many elements even when the data ends right there, and only after throws the
//! record away: one element for each bit, of up to 712 bytes. A file of a few MB made on purpose
//! asked for tens of GB, already for its thumbnail (audit 0.80.0, E.23). The counts are inside the
//! bits of the record, out of reach from here; its size and its type are not, and say how much
//! reading it can take: `need` adds that up before the library reads the drawing.

use std::collections::HashMap;
use std::io::Cursor;
use std::sync::{Arc, Mutex};

use acadrust::io::dwg::DwgReadOptions;
use acadrust::io::dwg::dwg_stream_readers::classes_reader::read_classes;
use acadrust::io::dwg::dwg_stream_readers::handle_reader::read_handles;
use acadrust::io::dwg::dwg_stream_readers::object_reader::DwgObjectReader;
use acadrust::io::dwg::dwg_stream_readers::object_reader::common::dxf_name_to_type_code;
use acadrust::types::DxfVersion;
use acadrust::{CadDocument, DwgReader, DxfError};

/// Drawings that may take more than this are read one at a time: the thumbnails go many together.
const ALONE: u64 = 256 << 20;

/// The version of a DWG before R13 that the library reads (R10, R11 and R12, by its first bytes).
/// Another reader of its own does, which writes the texts of the file as they are, line ends
/// included, into a DXF that it then reads: a file of 70 KB could write there counts for tens of
/// GB, and nothing of that DXF can be looked at from here (audit 0.80.0, E.43).
fn before_r13(bytes: &[u8]) -> Option<&'static str> {
    match bytes.get(..6)? {
        b"AC1006" => Some("AC1006"),
        b"AC1009" | b"AD1009" => Some("AC1009"),
        _ => None,
    }
}

/// The document of a DWG, on a computer with `ram` bytes of memory: refused when it is older than
/// R13, or when it may take more than half of them.
pub(crate) fn document(bytes: &[u8], ram: u64) -> Result<CadDocument, DxfError> {
    static ONE: Mutex<()> = Mutex::new(());
    if let Some(version) = before_r13(bytes) {
        return Err(DxfError::UnsupportedVersion(version.into()));
    }
    let options = DwgReadOptions::default().with_max_decompressed_bytes(may_unpack(bytes.len()));
    let mut reader = DwgReader::from_stream_with_options(Cursor::new(bytes), options);
    let need = need(&mut reader, ram);
    if crate::thumb_memory::over_half(need, ram) {
        log!("a DWG not read: it may take {} MiB", need >> 20);
        return Err(DxfError::Parse("the file declares many more elements than it holds".into()));
    }
    let _one = (need > ALONE).then(|| ONE.lock().unwrap_or_else(|e| e.into_inner()));
    reader.read()
}

/// What a DWG of `len` bytes may unpack to: 64 times its size, and 64 MiB however small (a picture
/// of one colour pasted in it packs to almost nothing). Of 67 real drawings the most is 13.7 times.
fn may_unpack(len: usize) -> usize {
    len.saturating_mul(64).max(64 << 20)
}

/// The bytes that reading the drawing may take at worst: its objects, the table of their places,
/// and the elements of the record that can ask for the most (each record is thrown away before the
/// next one is read, when it does not hold what it says). 0 for what the library does not read
/// either.
fn need(reader: &mut DwgReader<Cursor<&[u8]>>, ram: u64) -> u64 {
    let Ok(info) = reader.read_file_header() else { return 0 };
    let Ok(table) = reader.get_section_buffer("AcDb:Handles", &info) else { return 0 };
    let table_need = table.len() as u64 / 2 * PLACE;
    // Too much by itself: not made into a map.
    if crate::thumb_memory::over_half(table_need, ram) {
        return table_need;
    }
    let (Some(version), Ok(objects)) = (DxfVersion::parse(&info.version_string), reader.get_section_buffer("AcDb:AcDbObjects", &info)) else { return table_need };
    let objects = Arc::new(objects);
    let classes = reader.get_section_buffer("AcDb:Classes", &info).and_then(|b| read_classes(&b, version, info.acad_maintenance_version));
    let mut named = HashMap::new();
    for class in classes.iter().flat_map(|c| c.iter()) {
        let weight = weight_of_class(&class.dxf_name);
        named.entry(class.class_number).and_modify(|w: &mut u64| *w = weight.max(*w)).or_insert(weight);
    }
    let places: Vec<usize> = read_handles(&table).unwrap_or_default().into_values().filter_map(|p| usize::try_from(p.wrapping_sub(info.objects_base_offset)).ok()).collect();
    let len = objects.len() as u64;
    let Ok(types) = DwgObjectReader::new(objects.clone(), version, HashMap::new()) else { return table_need };
    let records = places.iter().filter_map(|&p| Some((record(objects.get(p..)?)?, types.type_code_at(p).ok()?)));
    records_need(records, len, &named).saturating_add(table_need).saturating_add(len)
}

/// What a place in the table of the objects takes, at least two bytes in the file: in the maps by
/// handle, and in the list of the records that were not read.
const PLACE: u64 = 300;

/// What the records, by size and type, may take: the most of one. Places that lead to the same
/// records again, which the library copies each time before it looks at them, are refused:
/// `objects` is the size of them all.
fn records_need(records: impl Iterator<Item = (u64, i16)>, objects: u64, named: &HashMap<i16, u64>) -> u64 {
    let (mut all, mut most) = (0u64, 0);
    for (size, code) in records {
        all = all.saturating_add(size);
        most = most.max(match code {
            MLINE => size.saturating_mul(8).min(32_767) * SEGMENTS,
            500.. => record_need(size, named.get(&code).copied().unwrap_or(RAW)),
            _ => record_need(size, weight(code)),
        });
        if all > objects.saturating_mul(4) {
            return u64::MAX;
        }
    }
    most
}

/// What a record of `size` bytes may take, with elements of `weight` bytes: one for each bit.
fn record_need(size: u64, weight: u64) -> u64 {
    size.saturating_mul(8).saturating_mul(weight)
}

/// What the shapes written as in a DWG inside a DXF may take, `bytes` in all.
pub(crate) fn shapes_need(bytes: u64) -> u64 {
    record_need(bytes, OTHER)
}

/// The size of the record at the start of `at`, as the library reads it (pieces of 15 bits); `None`
/// when it does not fit, which is an error for the library too.
fn record(at: &[u8]) -> Option<u64> {
    let mut size = 0;
    for (i, piece) in at.as_chunks::<2>().0.iter().take(5).enumerate() {
        let piece = u64::from(u16::from_le_bytes(*piece));
        size |= (piece & 0x7fff) << (15 * i);
        if piece & 0x8000 == 0 {
            return (size <= at.len() as u64).then_some(size);
        }
    }
    None
}

/// The bytes of an element of a record, the largest that its reader makes by a count
/// (`the_sizes_are_those_of_this_library`): the cells of tables, the parts of lofts.
const LARGEST: u64 = 712;
/// Of all the other records: the wires of a solid, the values of a field.
const OTHER: u64 = 192;
/// Of the records kept as they are, or read as bytes: only the handles of who looks at them.
const RAW: u64 = 16;

/// A multiline has at most 32,767 vertices, each with up to 255 lines of 48 bytes that are not
/// counted against the bits left.
const MLINE: i16 = 47;
const SEGMENTS: u64 = 96 + 255 * 48;

/// The weight of a record of the type `code`: fixed, or one of the library's own for the classes
/// (`dxf_name_to_type_code`), which it takes from the file too.
fn weight(code: i16) -> u64 {
    match code {
        // OLEFRAME, OLE2FRAME, XRECORD, VBA_PROJECT and the proxies.
        43 | 74 | 79 | 81 | 498 | 499 => RAW,
        // Tables, their contents, styles and templates, and the lofted surfaces.
        -16 | 105 | 106 | 143 | -8 => LARGEST,
        _ => OTHER,
    }
}

/// The weight of a record of the class `name`.
fn weight_of_class(name: &str) -> u64 {
    let name = name.trim().to_uppercase();
    match dxf_name_to_type_code(&name) {
        _ if matches!(&*name, "TABLEGEOMETRY" | "CELLSTYLEMAP") || name.contains("LOFT") || name.starts_with("ACDBASSOC") => LARGEST,
        // Of Civil 3D and Architecture: kept as they are.
        _ if name.starts_with("AEC") => RAW,
        Some(code) => weight(code),
        None => OTHER,
    }
}

#[cfg(test)]
mod tests;
