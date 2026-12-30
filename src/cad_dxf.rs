//! The document of a DWG or DXF file, as `acadrust` reads it, for whoever needs one (`cad`,
//! `cad_meta`, `cad_convert`), with what the library does not check by itself: what a DWG can take
//! (`cad_dwg`), and the counts a DXF declares.
//!
//! Many records of a DXF say how many elements follow ("93", then "1000000"), and the library
//! makes that many of them even when the record ends right there, some of them one inside the
//! other: a file of a few lines takes all the memory or never ends (audit 0.80.0, C30b.2 and
//! C30b.d5). Every element really written has at least a pair of its own in the record, so the
//! counts of a record together cannot be more than its pairs: `counts_fit` reads the pairs before
//! the library does.

use std::io::Cursor;

use acadrust::io::dxf::GroupCodeValueType;
use acadrust::io::dxf::code_page::{decode_legacy_escapes, decode_mif_escapes, has_legacy_escape};
use acadrust::{CadDocument, DxfError, DxfReader};

/// The document of the drawing `name`: a DWG by its extension, a DXF otherwise.
pub(crate) fn document(bytes: &[u8], name: &str) -> Result<CadDocument, DxfError> {
    if name.to_lowercase().ends_with(".dwg") {
        return crate::cad_dwg::document(bytes, crate::thumb_memory::ram());
    }
    if !counts_fit(bytes, crate::thumb_memory::ram()) {
        return Err(DxfError::Parse("the file declares many more elements than it holds".into()));
    }
    DxfReader::from_reader(Cursor::new(bytes.to_vec())).and_then(|r| r.read())
}

/// Elements declared and not there that a file may have, all its records together: some of the
/// codes of `COUNTS` are also flags or versions in the same record.
const ALLOWANCE: i64 = 200_000;

/// Elements the library makes at most for one count, where it has a cap.
const CAP: i64 = 100_000;
/// Where it has none.
const NO_CAP: i64 = i64::MAX;

/// The counts `acadrust` makes elements by, from the loops and the reserves of its DXF reader:
/// the record or the subclass (code 100), the code, how many values of
/// that code come before the count, the library's own cap. To look at again with a new version of
/// the library (`the_counts_are_those_of_this_library`).
const COUNTS: &[(&str, i32, u32, i64)] = &[
    // The lines, the dashes, the vertices, the knots, the points, the seeds: at the end of the
    // file these loops go on to the last number.
    ("HATCH", 78, 0, NO_CAP),
    ("HATCH", 79, 0, NO_CAP),
    ("HATCH", 93, 0, NO_CAP),
    ("HATCH", 95, 0, NO_CAP),
    ("HATCH", 96, 0, NO_CAP),
    ("HATCH", 97, 0, NO_CAP),
    ("HATCH", 98, 0, NO_CAP),
    ("MPOLYGON", 78, 0, NO_CAP),
    ("MPOLYGON", 79, 0, NO_CAP),
    ("MPOLYGON", 93, 0, NO_CAP),
    ("MPOLYGON", 95, 0, NO_CAP),
    ("MPOLYGON", 96, 0, NO_CAP),
    ("MPOLYGON", 97, 0, NO_CAP),
    ("MPOLYGON", 98, 0, NO_CAP),
    // A negative one is no count but a panic (`count`).
    (DASHES, 73, 0, NO_CAP),
    ("FIELD", 93, 0, 20_000),
    ("ACDBFIELD", 93, 0, 20_000),
    // The rows; from the first cell on (`FIRST_CELL`) the code is a flag.
    ("ACAD_TABLE", 91, 0, NO_CAP),
    ("TABLE", 91, 0, NO_CAP),
    // The geometry of a cell; outside the cells (`IN_CELL`) the code is a flag.
    ("TABLECONTENT", 92, 0, NO_CAP),
    ("TABLETEMPLATE", 92, 0, NO_CAP),
    ("AcDbSectionSymbol", 90, 0, 1_000_000),
    ("AcDbLSPointComponent", 93, 0, NO_CAP),
    ("AcDbLSStrokePatternComponent", 93, 0, NO_CAP),
    ("AcDbLSInternalComponent", 93, 0, NO_CAP),
    ("AcDbBlockLookupAction", 93, 0, NO_CAP),
    ("AcDbHatchObjectContextData", 78, 0, CAP),
    ("AcDbHatchObjectContextData", 79, 0, CAP),
    ("AcDbHatchObjectContextData", 90, 0, CAP),
    ("AcDbHatchObjectContextData", 93, 0, CAP),
    ("AcDbHatchObjectContextData", 95, 0, CAP),
    ("AcDbHatchObjectContextData", 96, 0, CAP),
    ("AcDbHatchObjectContextData", 97, 0, CAP),
    ("AcDbMTextObjectContextData", 72, 0, CAP),
    ("AcDbAnnotScaleObjectContextData", 70, 0, CAP),
    ("AcDbAnnotScaleObjectContextData", 72, 0, CAP),
    ("AcDbLeaderObjectContextData", 70, 0, CAP),
    ("AcDbSpatialIndex", 90, 0, CAP),
    ("AcDbLayerFilter", 90, 0, CAP),
    ("OdDbPartialViewingIndex", 90, 0, CAP),
    ("AcDbSectionManager", 90, 0, CAP),
    ("AcDbSectionSettings", 92, 0, CAP),
    ("AcDbSectionSettings", 93, 0, CAP),
    ("AcDbLightList", 90, 0, CAP),
    ("AcDbPointCloudColorMap", 90, 0, CAP),
    ("AcDbContextDataManager", 90, 0, CAP),
    ("AcDbContextDataManager", 91, 0, CAP),
    ("AcDbSunStudy", 91, 0, CAP),
    ("AcDbDataTable", 90, 0, CAP),
    // The rows, made for every column (`TABLE_OF_DATA`).
    ("AcDbDataTable", 91, 0, CAP),
    ("AcDbDataLink", 94, 0, CAP),
    ("AcDbPersSubentManager", 90, 0, CAP),
    // After flags, places, widths and a transparency that is a large number.
    ("AcDbSectionViewStyle", 90, 8, CAP),
    ("AcDbViewRep", 70, 0, CAP),
    ("AcDbViewRep", 90, 0, CAP),
    ("AcDbViewRep", 91, 0, CAP),
    ("AcDbViewRepModelSpaceViewSelSet", 90, 0, CAP),
    ("AcDbAssocVariable", 90, 0, NO_CAP),
    // One after the other (`in_a_row`). Not the rest of `AcDbAssoc`, read without loops: real
    // drawings have 2147483647 there.
    ("AcDbAssocAction", 90, 0, CAP),
    ("AcDbAssocNetwork", 90, 0, CAP),
    ("AcDbAssocParamBasedActionBody", 90, 0, CAP),
    ("AcDbAssocCompoundActionParam", 90, 0, CAP),
    ("AcDbAssocArrayCommonParameters", 90, 0, CAP),
    ("AcDbAssocArrayActionBody", 90, 0, CAP),
    ("AcDbAssocArrayModifyActionBody", 90, 0, CAP),
    ("AcDbAssocMLeaderActionBody", 90, 0, CAP),
    ("AcDbAssocViewRepHatchManager", 90, 0, CAP),
    ("AcDbAssoc2dConstraintGroup", 90, 0, CAP),
];

const FIRST_CELL: i32 = 171;
const IN_CELL: &str = "TABLECELL_BEGIN";
const OUT_OF_CELL: &str = "TABLECELL_END";
/// What has a reader of its own inside a cell, which goes on to its own end.
const OPEN_IN_A_CELL: [(i32, &str); 3] = [(1, "TABLEFORMAT_BEGIN"), (301, "CUSTOMDATA"), (302, "CONTENT")];
const DASHES: &str = "LTYPE";
const TABLE_OF_DATA: &str = "AcDbDataTable";

/// Whether the counts of the record `of` and their elements are read one after the other from one
/// list, by code: the first count too large takes all that is left, and the ones after it are zero.
/// So not all the numbers together, which in real drawings are mostly names of nodes and grow with
/// their square, but the largest of each part. A part starts with a code 1: the nodes of a
/// constraint group are read each within its own.
fn in_a_row(of: &str) -> bool {
    of.starts_with("AcDbAssoc") || of == "AcDbPersSubentManager"
}

/// How many elements of the record `of` weigh as one of the others. Even part by part the names of
/// the nodes can be larger than what is there, and there an element is a number of four bytes,
/// against tens or hundreds: an eighth, room for a group of over a thousand nodes.
fn weight(of: &str) -> i64 {
    if matches!(of, "AcDbAssoc2dConstraintGroup" | "AcDbPersSubentManager") { 8 } else { 1 }
}

/// What `scan` finds in a DXF.
#[derive(Default)]
struct Found {
    /// The elements declared by the counts, and not in the record of each.
    missing: i64,
    /// The steps to look for the ends of the parameters of the record with the most (`PARAMETERS`).
    steps: i64,
    /// The bytes of the shapes written as in a DWG inside a surface or a solid (`BODIES`).
    bodies: u64,
}

/// Steps the library may do in one record; the most in the real drawings is far less.
const STEPS: i64 = 200_000_000;

/// The records whose parameters are read by looking, for each, for the start of the next in all
/// that is left: a record made on purpose has none, and took minutes (audit 0.80.0, E.22).
const PARAMETERS: [&str; 3] = ["AcDbAssocAction", "AcDbAssocNetwork", "AcDbAssocParamBasedActionBody"];

/// The records with shapes inside written as in a DWG, whose counts are believed up to a point for
/// each bit (`cad_dwg`): the profiles and paths of surfaces and of the history of solids. In an
/// XRECORD, those after a code 92.
const BODIES: [&str; 4] = ["EXTRUDEDSURFACE", "LOFTEDSURFACE", "REVOLVEDSURFACE", "SWEPTSURFACE"];
const HISTORY: &str = "ACSH_";
const XRECORD: &str = "XRECORD";

/// Whether a DXF holds about as many elements as its records declare (see above), on a computer
/// with `ram` bytes of memory.
fn counts_fit(bytes: &[u8], ram: u64) -> bool {
    let found = scan(bytes);
    found.missing <= ALLOWANCE && found.steps <= STEPS && !crate::thumb_memory::over_half(crate::cad_dwg::shapes_need(found.bodies), ram)
}

/// Reads the records of a DXF, up to one that already declares too much.
fn scan(bytes: &[u8]) -> Found {
    let (mut found, mut record) = (Found::default(), Record::default());
    let mut end = |record: &Record| {
        found.missing = found.missing.saturating_add(record.missing());
        found.steps = found.steps.max(record.ones.saturating_mul(record.pairs));
        found.bodies = found.bodies.saturating_add(record.bodies);
        found.missing > ALLOWANCE
    };
    let pairs = Pairs::new(bytes);
    let text = matches!(pairs, Pairs::Text(_));
    for (code, value) in pairs {
        if code == 0 && !record.group && end(&record) {
            return found;
        }
        record.pair(code, &value, text);
    }
    end(&record);
    found
}

/// Values a rule of `COUNTS` met in the record being read.
struct Met {
    rule: usize,
    seen: u32,
    sum: i64,
    /// Of a rule `in_a_row`, the largest number of the part being read; `sum` is what the parts
    /// before it miss.
    top: i64,
}

#[derive(Default)]
struct Record {
    /// The rules of the record's name and of the subclass being read.
    by_name: Vec<usize>,
    by_subclass: Vec<usize>,
    met: Vec<Met>,
    pairs: i64,
    /// The codes 1 of a record of `PARAMETERS`: at most as many parameters.
    ones: i64,
    /// Of `Found`, and whether the binary data of this record are shapes.
    bodies: u64,
    shapes: bool,
    xrecord: bool,
    /// The pairs before the part being read (`in_a_row`).
    part: i64,
    in_cell: bool,
    /// Something in the cell may take the end of the cell for itself: it goes on to the end.
    stuck: bool,
    /// A group is open (`102`, `{…`): some readers of the library go on to its end (`102`, `}`)
    /// whatever comes, also the start of another record. Others do not, and real drawings have
    /// groups with another end (`ATTRRECORD}`): what starts in a group goes on with the record
    /// before it, by the rules of both.
    group: bool,
    /// The first cell of a table was met.
    cells: bool,
}

impl Record {
    fn pair(&mut self, code: i32, value: &[u8], text: bool) {
        if code == 0 {
            let name = String::from_utf8_lossy(value).trim().to_uppercase();
            let all = escaped(value);
            let (shapes, xrecord) = (all || BODIES.contains(&&*name) || name.starts_with(HISTORY), all || name == XRECORD);
            if !self.group {
                *self = Record::default();
            }
            self.shapes |= shapes;
            self.xrecord |= xrecord;
        }
        match code {
            0 if self.group => {
                let new = rules(value).into_iter().filter(|r| !self.by_name.contains(r)).collect::<Vec<_>>();
                self.by_name.extend(new);
                self.by_subclass.retain(|r| !self.by_name.contains(r));
                self.cells = false;
            }
            0 => self.by_name = rules(value),
            // A subclass called as its record: its counts once.
            100 => {
                if !self.group {
                    self.by_subclass.clear();
                }
                let new = rules(value).into_iter().filter(|r| !self.by_name.contains(r) && !self.by_subclass.contains(r)).collect::<Vec<_>>();
                self.by_subclass.extend(new);
            }
            _ => {
                if code == 1 {
                    let pairs = self.pairs - self.part;
                    for m in &mut self.met {
                        m.sum = m.sum.saturating_add((std::mem::take(&mut m.top) - pairs).max(0));
                    }
                    self.part = self.pairs;
                }
                self.pairs += 1;
                self.shapes |= self.xrecord && code == 92;
                if code == 310 && self.shapes {
                    // Two letters for each byte in a text.
                    self.bodies += value.len() as u64 / if text { 2 } else { 1 };
                }
                self.ones += i64::from(code == 1 && self.by_name.iter().chain(&self.by_subclass).any(|&r| PARAMETERS.contains(&COUNTS[r].0)));
                self.places(code, value);
                for i in 0..self.by_name.len() + self.by_subclass.len() {
                    let rule = self.by_name.get(i).copied().unwrap_or_else(|| self.by_subclass[i - self.by_name.len()]);
                    if COUNTS[rule].1 == code && !self.a_flag(COUNTS[rule].0) {
                        self.count(rule, value);
                    }
                }
            }
        }
    }

    /// What the pair says of where the record is: in a group, in a cell.
    fn places(&mut self, code: i32, value: &[u8]) {
        if code == 102 {
            self.group = value.contains(&b'{') || escaped(value) || self.group && value.trim_ascii() != b"}";
        }
        self.cells |= code == FIRST_CELL && !self.group;
        self.stuck |= self.in_cell && OPEN_IN_A_CELL.iter().any(|(c, what)| *c == code && reads_as(value, what));
        if code == 1 && reads_as(value, IN_CELL) {
            self.in_cell = true;
        } else if code == 309 && value == OUT_OF_CELL.as_bytes() && !self.stuck && !self.group {
            self.in_cell = false;
        }
    }

    /// Whether the code that is a count elsewhere in the record `of` is a flag here.
    fn a_flag(&self, of: &str) -> bool {
        match of {
            "ACAD_TABLE" | "TABLE" => self.cells,
            "TABLECONTENT" | "TABLETEMPLATE" => !self.in_cell,
            _ => false,
        }
    }

    fn count(&mut self, rule: usize, value: &[u8]) {
        let i = self.met.iter().position(|m| m.rule == rule).unwrap_or_else(|| {
            self.met.push(Met { rule, seen: 0, sum: 0, top: 0 });
            self.met.len() - 1
        });
        let met = &mut self.met[i];
        met.seen += 1;
        let (of, _, skip, cap) = COUNTS[rule];
        if met.seen > skip {
            let n = if of == DASHES && value.trim_ascii().starts_with(b"-") { NO_CAP } else { number(value).min(cap) };
            if in_a_row(of) { met.top = met.top.max(n) } else { met.sum = met.sum.saturating_add(n) }
        }
    }

    fn missing(&self) -> i64 {
        let sum = |of: &str, code: i32| self.met.iter().find(|m| COUNTS[m.rule].0 == of && COUNTS[m.rule].1 == code).map_or(0, |m| m.sum);
        let missing = |m: &Met| match COUNTS[m.rule] {
            (of, ..) if in_a_row(of) => m.sum.saturating_add((m.top - (self.pairs - self.part)).max(0)) / weight(of),
            (TABLE_OF_DATA, 91, ..) => m.sum.saturating_mul(sum(TABLE_OF_DATA, 90)) - self.pairs,
            _ => m.sum - self.pairs,
        };
        self.met.iter().map(|m| missing(m).max(0)).fold(0, i64::saturating_add)
    }
}

/// The rules of a record or subclass. A name written with escapes, which the library undoes
/// (`\U+0041`), has them all: no program writes one so.
fn rules(name: &[u8]) -> Vec<usize> {
    let name = name.trim_ascii();
    let all = escaped(name);
    (0..COUNTS.len()).filter(|&i| all || name.eq_ignore_ascii_case(COUNTS[i].0.as_bytes())).collect()
}

/// Whether the library reads `value` as something else than it is written: an escape it undoes, or
/// a byte order mark.
fn escaped(value: &[u8]) -> bool {
    value.contains(&b'^') || marked(value) || has_legacy_escape(&String::from_utf8_lossy(value))
}

/// Whether `value` starts with a byte order mark: with a code page the library takes it away, and
/// reads the rest as UTF-8 or UTF-16.
fn marked(value: &[u8]) -> bool {
    matches!(value, [0xef, 0xbb, 0xbf, ..] | [0xff, 0xfe, ..] | [0xfe, 0xff, ..])
}

/// Whether the library may read `value` as `what`: written so, after a byte order mark, or with
/// escapes that give it (of the two kinds, or of the one it undoes in UTF-8).
fn reads_as(value: &[u8], what: &str) -> bool {
    let text = String::from_utf8_lossy(value);
    text == what || marked(value) || has_legacy_escape(&text) && (decode_mif_escapes(&text) == what || decode_legacy_escapes(&text) == what)
}

/// The number the library reads in `value`, never less: what it does not read is zero for it, and
/// where that is not sure (escapes, letters out of ASCII, a number that does not fit) the largest.
fn number(value: &[u8]) -> i64 {
    match std::str::from_utf8(value).map(|v| v.trim().parse::<i64>()) {
        Ok(Ok(n)) if i32::try_from(n).is_ok() => n.max(0),
        // Too large for an `i64` is still a number where the library reads a `usize`.
        Ok(Err(e)) if value.is_ascii() && !escaped(value) && *e.kind() != std::num::IntErrorKind::PosOverflow => 0,
        _ => NO_CAP,
    }
}

/// The code and value pairs of a DXF, text or binary, as the library takes them one after the
/// other.
enum Pairs<'a> {
    Text(&'a [u8]),
    /// Whether the codes are of one byte, as before AutoCAD R13.
    Binary(&'a [u8], bool),
}

const SENTINEL: &[u8] = b"AutoCAD Binary DXF\r\n\x1a\0";

impl<'a> Pairs<'a> {
    fn new(bytes: &'a [u8]) -> Pairs<'a> {
        match bytes.strip_prefix(SENTINEL) {
            Some(rest) => Pairs::Binary(rest, matches!(rest, [0, 0x20..=0x7e, ..])),
            None => Pairs::Text(bytes),
        }
    }
}

/// The next `n` bytes of `rest`, taken out of it.
fn take<'a>(rest: &mut &'a [u8], n: usize) -> Option<&'a [u8]> {
    let (taken, left) = rest.split_at_checked(n)?;
    *rest = left;
    Some(taken)
}

/// What comes before the next `end`, taken out of `rest` with it.
fn until<'a>(rest: &mut &'a [u8], end: u8) -> Option<&'a [u8]> {
    if rest.is_empty() {
        return None;
    }
    let n = rest.iter().position(|&b| b == end).unwrap_or(rest.len());
    let taken = take(rest, n)?;
    *rest = rest.get(1..).unwrap_or_default();
    Some(taken)
}

fn line<'a>(rest: &mut &'a [u8]) -> Option<&'a [u8]> {
    until(rest, b'\n').map(|l| l.strip_suffix(b"\r").unwrap_or(l))
}

impl<'a> Iterator for Pairs<'a> {
    type Item = (i32, std::borrow::Cow<'a, [u8]>);

    fn next(&mut self) -> Option<Self::Item> {
        match self {
            Pairs::Text(rest) => loop {
                // A line that is not a code: an error of the library, which goes on from the next.
                if let Some(code) = std::str::from_utf8(line(rest)?).ok().and_then(|l| l.trim().parse().ok()) {
                    return Some((code, line(rest)?.into()));
                }
            },
            Pairs::Binary(rest, one_byte) => {
                let two = |rest: &mut &[u8]| take(rest, 2).map(|b| i32::from(i16::from_le_bytes([b[0], b[1]])));
                let code = match *one_byte {
                    true => match take(rest, 1)?[0] {
                        255 => two(rest)?,
                        code => i32::from(code),
                    },
                    false => two(rest)?,
                };
                use GroupCodeValueType::*;
                let whole = |b: &[u8]| {
                    let mut all = [if b.last()? & 0x80 == 0 { 0 } else { 0xff }; 8];
                    all[..b.len()].copy_from_slice(b);
                    Some(i64::from_le_bytes(all).to_string().into_bytes())
                };
                let value = match GroupCodeValueType::from_raw_code(code) {
                    Double => take(rest, 8).map(|_| Vec::new())?.into(),
                    Int16 | Byte => whole(take(rest, 2)?)?.into(),
                    Int32 => whole(take(rest, 4)?)?.into(),
                    Int64 => whole(take(rest, 8)?)?.into(),
                    Bool => whole(take(rest, 1)?)?.into(),
                    BinaryData => {
                        let n = take(rest, 1)?[0];
                        take(rest, usize::from(n))?.into()
                    }
                    _ => until(rest, 0)?.into(),
                };
                Some((code, value))
            }
        }
    }
}

#[cfg(test)]
mod tests;
