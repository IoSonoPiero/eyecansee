//! The layers of a PDF (engine 1.3, PDF38): its optional content groups, read with hayro's syntax,
//! and the file with some of them hidden, for PDFium to draw. PDFium has no way to change what is
//! shown of a document it has open; it draws what the file's default configuration (`/D` of
//! `/OCProperties`) says. So the engine adds to the file's bytes, in memory, an update as a PDF
//! writer would append (ISO 32000, 7.5.6): the object that holds `/D` written again with every
//! layer on but those hidden, and each layer that says its own view state (`/Usage /View`, which
//! PDFium follows whatever `/D` says) without it. The file on disk is not touched.
//!
//! Not changed: an encrypted file (what is copied would be read with another key), and one whose
//! objects or trailer this cannot follow; its layers are listed as the file shows them.

use hayro::hayro_syntax::Pdf;
use hayro::hayro_syntax::object::{Array, Dict, MaybeRef, Name, ObjRef, Object, ObjectIdentifier};

use crate::lex;

/// The most layers and rows read: past them, the rest left out.
pub const MAX_ROWS: usize = 2000;
/// The deepest nesting of the list followed.
const MAX_DEPTH: u32 = 32;
/// The most items of the list visited, rows or not: a list that holds itself adds no row and would
/// be visited 2^32 times through its 32 levels (S.5, audit 15/12). Five times the rows: a file
/// that lists its layers has fewer items than that.
const MAX_VISITS: usize = 5 * MAX_ROWS;
/// The longest name said, in characters, and the most layers in all the groups together (N09.1,
/// audit 30/12): EyeCanSee takes no more (its `pdf_layers`).
const MAX_NAME: usize = 200;
const MAX_GROUPED: usize = 100_000;

/// A row of the list of layers, as the file orders them (`/Order`).
#[derive(Debug, PartialEq)]
pub struct Row {
    /// How far in: 0 at the top, 1 under the row before at 0, …
    pub depth: u32,
    /// The layer's place in `/OCGs`, what `render … hide` names; `None` for a title.
    pub ocg: Option<u32>,
    /// Shown when the file is opened.
    pub on: bool,
    /// The file asks that it not be changed (`/Locked`).
    pub locked: bool,
    pub name: String,
}

/// The layers of a file: none, for a file without.
#[derive(Debug, Default, PartialEq)]
pub struct Layers {
    pub rows: Vec<Row>,
    /// The groups of which at most one is on at a time (`/RBGroups`), as places in `/OCGs`.
    pub groups: Vec<Vec<u32>>,
    /// The engine can draw it with some hidden (`with_hidden`).
    pub changeable: bool,
}

/// What `/OCProperties` of a file says, and where its `/D` is written.
struct Found<'a> {
    ocgs: Vec<(ObjRef, Dict<'a>)>,
    d: Option<Dict<'a>>,
    /// The object `/D` is in, written again with a new `/D`: itself, or the dictionary that has it
    /// directly, and the keys from it down to `/D`.
    holder: (ObjRef, Dict<'a>),
    path: Vec<&'static [u8]>,
}

fn id(r: ObjRef) -> ObjectIdentifier {
    r.into()
}

/// The dictionary at `key` of `dict`, and the object it is in when it is one of its own.
fn step<'a>(pdf: &'a Pdf, dict: &Dict<'a>, key: &[u8]) -> Option<(Dict<'a>, Option<ObjRef>)> {
    match dict.get_raw::<Dict>(key)? {
        MaybeRef::Ref(r) => Some((pdf.xref().get::<Dict>(id(r))?, Some(r))),
        MaybeRef::NotRef(d) => Some((d, None)),
    }
}

fn find(pdf: &Pdf) -> Option<Found<'_>> {
    let xref = pdf.xref();
    let root_id = xref.root_id();
    let root: Dict = xref.get(root_id)?;
    let mut holder = (ObjRef::new(root_id.obj_number, root_id.gen_number), root.clone());
    let (ocp, own) = step(pdf, &root, b"OCProperties")?;
    let mut path = vec![&b"OCProperties"[..]];
    if let Some(r) = own {
        holder = (r, ocp.clone());
        path.clear();
    }
    let d = match step(pdf, &ocp, b"D") {
        Some((d, Some(r))) => {
            holder = (r, d.clone());
            path.clear();
            Some(d)
        }
        Some((d, None)) => {
            path.push(b"D");
            Some(d)
        }
        None => {
            path.push(b"D");
            None
        }
    };
    let list: Array = ocp.get(b"OCGs")?;
    let ocgs = list.raw_iter().filter_map(|o| o.as_obj_ref()).filter_map(|r| Some((r, xref.get::<Dict>(id(r))?))).take(MAX_ROWS).collect();
    Some(Found { ocgs, d, holder, path })
}

/// The references of the array at `key` of `/D`.
fn refs(d: Option<&Dict>, key: &[u8]) -> Vec<ObjRef> {
    d.and_then(|d| d.get::<Array>(key)).map(|a| a.raw_iter().filter_map(|o| o.as_obj_ref()).collect()).unwrap_or_default()
}

fn name_is(n: Option<Name>, what: &[u8]) -> bool {
    n.is_some_and(|n| n.as_ref() == what)
}

/// The layers of the file `data` (taken, not copied), opened with `password` (`""`: none, as a
/// file that asks no password); none when it has none, or hayro cannot read it.
pub fn read(data: impl Into<hayro::hayro_syntax::PdfData>, password: &str) -> Layers {
    let Ok(pdf) = Pdf::new_with_password(data, password) else { return Layers::default() };
    let data = pdf.data().as_ref();
    let Some(f) = find(&pdf) else { return Layers::default() };
    if f.ocgs.is_empty() {
        return Layers::default();
    }
    let (mut rows, groups) = rows_of(&pdf, &f);
    rows.retain(|r| r.depth != u32::MAX);
    let changeable = build(data, &pdf, &f, &[]).is_some();
    Layers { rows, groups, changeable }
}

/// The rows of the panel and the groups, as `/D` gives them.
fn rows_of(pdf: &Pdf, f: &Found) -> (Vec<Row>, Vec<Vec<u32>>) {
    let d = f.d.as_ref();
    let (on, off, locked) = (refs(d, b"ON"), refs(d, b"OFF"), refs(d, b"Locked"));
    let base_on = !name_is(d.and_then(|d| d.get::<Name>(b"BaseState")), b"OFF");
    let place = |r: ObjRef| f.ocgs.iter().position(|(o, _)| *o == r).map(|i| i as u32);
    let row = |depth: u32, i: u32| {
        let (r, ocg) = &f.ocgs[i as usize];
        // PDFium follows a layer's own view state whatever `/D` says (tried on 8/12/2026).
        let view = ocg.get::<Dict>(b"Usage").and_then(|u| u.get::<Dict>(b"View")).and_then(|v| v.get::<Name>(b"ViewState"));
        let shown = match view {
            Some(v) => v.as_ref() == b"ON",
            None if off.contains(r) => false,
            None => on.contains(r) || base_on,
        };
        let name = ocg.get::<hayro::hayro_syntax::object::String>(b"Name").map(|s| short(s.as_bytes())).unwrap_or_default();
        Row { depth, ocg: Some(i), on: shown, locked: locked.contains(r), name }
    };
    let mut rows = Vec::new();
    match d.and_then(|d| d.get::<Array>(b"Order")) {
        Some(order) => walk(pdf, &order, 0, &place, &row, &mut rows, &mut 0),
        None => rows.extend((0..f.ocgs.len() as u32).map(|i| row(0, i))),
    }
    rows.truncate(MAX_ROWS);
    // The layers not in the list, as the file has them: the panel does not change them.
    let listed: Vec<u32> = rows.iter().filter_map(|r| r.ocg).collect();
    rows.extend((0..f.ocgs.len() as u32).filter(|i| !listed.contains(i)).map(|i| Row { depth: u32::MAX, ..row(0, i) }));
    let mut room = MAX_GROUPED;
    let mut group = |a: Array| {
        let g: Vec<u32> = a.raw_iter().filter_map(|o| o.as_obj_ref().and_then(place)).take(room).collect();
        room -= g.len();
        g
    };
    let groups = d.and_then(|d| d.get::<Array>(b"RBGroups")).map(|g| g.iter::<Array>().take(MAX_ROWS).map(&mut group).collect()).unwrap_or_default();
    (rows, groups)
}

/// The name `b` as `text`, one longer than `MAX_NAME` cut; not read further than that takes (at
/// most four bytes a character, and the mark before them).
fn short(b: &[u8]) -> String {
    let s = text(&b[..b.len().min(4 * MAX_NAME + 8)]);
    if s.chars().count() <= MAX_NAME { s } else { s.chars().take(MAX_NAME - 1).chain(['…']).collect() }
}

/// The rows of `/Order` (ISO 32000, 8.11.4.3): a layer is a row; an array after it, its rows one
/// step in; an array that starts with a text, a title with its rows one step in. At most
/// `MAX_VISITS` items in all, counted in `visits`.
fn walk(pdf: &Pdf, list: &Array, depth: u32, place: &impl Fn(ObjRef) -> Option<u32>, row: &impl Fn(u32, u32) -> Row, rows: &mut Vec<Row>, visits: &mut usize) {
    if depth > MAX_DEPTH {
        return;
    }
    let mut items = list.raw_iter().peekable();
    if let Some(MaybeRef::NotRef(Object::String(s))) = items.peek() {
        rows.push(Row { depth: depth.saturating_sub(1), ocg: None, on: false, locked: false, name: short(s.as_bytes()) });
        items.next();
    }
    for item in items {
        *visits += 1;
        if rows.len() >= MAX_ROWS || *visits > MAX_VISITS {
            return;
        }
        let inner = match item {
            MaybeRef::Ref(r) => match place(r) {
                Some(i) => {
                    rows.push(row(depth, i));
                    None
                }
                None => pdf.xref().get::<Array>(id(r)),
            },
            MaybeRef::NotRef(Object::Array(a)) => Some(a),
            MaybeRef::NotRef(_) => None,
        };
        if let Some(a) = inner {
            walk(pdf, &a, depth + 1, place, row, rows, visits);
        }
    }
}

/// A text string of the file (ISO 32000, 7.9.2.2): UTF-16BE or UTF-8 after their marks, else
/// PDFDocEncoding; control characters as spaces, on one line.
pub fn text(b: &[u8]) -> String {
    let s: String = if let Some(rest) = b.strip_prefix(&[0xfe, 0xff]) {
        char::decode_utf16(rest.as_chunks::<2>().0.iter().map(|c| u16::from_be_bytes(*c))).map(|c| c.unwrap_or('\u{fffd}')).collect()
    } else if let Some(rest) = b.strip_prefix(&[0xef, 0xbb, 0xbf]) {
        String::from_utf8_lossy(rest).into_owned()
    } else {
        b.iter().map(|&c| pdf_doc(c)).collect()
    };
    s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect::<String>().trim().to_string()
}

/// A byte of PDFDocEncoding: Latin-1 but for 0x80 to 0x9F and 0xA0 (the euro).
fn pdf_doc(c: u8) -> char {
    const HIGH: &str = "•†‡…—–ƒ⁄‹›−‰„“”‘’‚™ﬁﬂŁŒŠŸŽıłœšž\u{fffd}€";
    match c {
        0x80..=0xa0 => HIGH.chars().nth(usize::from(c - 0x80)).unwrap_or('\u{fffd}'),
        c => char::from(c),
    }
}

/// The file `data` with the layers `hidden` (places in `/OCGs`) off and all the others on, as an
/// update added to a copy of its bytes, the only one made; `None` when it cannot be changed.
pub fn with_hidden(data: impl Into<hayro::hayro_syntax::PdfData>, hidden: &[u32]) -> Option<Vec<u8>> {
    let pdf = Pdf::new(data).ok()?;
    let f = find(&pdf)?;
    build(pdf.data().as_ref(), &pdf, &f, hidden)
}

/// `with_hidden` of the file `data` read as `pdf`: the layers of the list `hidden` off, the others
/// of the list on; those not in the list (`depth` `u32::MAX` in `rows_of`) as the file has them.
fn build(data: &[u8], pdf: &Pdf, f: &Found, hidden: &[u32]) -> Option<Vec<u8>> {
    let t = trailer(data)?;
    let (rows, _) = rows_of(pdf, f);
    let unlisted = |i: u32| rows.iter().any(|r| r.ocg == Some(i) && r.depth == u32::MAX);
    let off_by_default = rows.iter().filter(|r| r.depth == u32::MAX && !r.on).filter_map(|r| r.ocg);
    let off: Vec<String> = hidden.iter().copied().filter(|i| !unlisted(*i)).chain(off_by_default).filter_map(|i| f.ocgs.get(i as usize)).map(|(r, _)| format!("{} {} R", r.obj_number, r.gen_number)).collect();
    let off = format!("[{}]", off.join(" "));
    let d = f.d.as_ref().map_or(&b"<< >>"[..], |d| d.data());
    let d = lex::rewrite(d, &[&b"ON"[..], b"AS"], &[(&b"BaseState"[..], &b"/ON"[..]), (b"OFF", off.as_bytes())])?;
    let (r, holder) = &f.holder;
    let mut objects = vec![(*r, replace(holder.data(), &f.path, &d)?)];
    for (i, (r, ocg)) in f.ocgs.iter().enumerate() {
        if ocg.contains_key(b"Usage") && !unlisted(i as u32) && !objects.iter().any(|(o, _)| o == r) {
            objects.push((*r, lex::rewrite(ocg.data(), &[&b"Usage"[..]], &[])?));
        }
    }
    Some(update(data, &t, objects))
}

/// The dictionary `raw` with the value at the keys `path` (each in the one before) now `new`.
fn replace(raw: &[u8], path: &[&[u8]], new: &[u8]) -> Option<Vec<u8>> {
    let Some((first, rest)) = path.split_first() else { return Some(new.to_vec()) };
    let inner = match lex::get(raw, first) {
        Some(v) => replace(v, rest, new)?,
        None if rest.is_empty() => new.to_vec(),
        None => return None,
    };
    lex::rewrite(raw, &[], &[(first, &inner)])
}

/// The last section of a file's cross-reference: where it starts, whether it is a stream, and
/// what of its trailer the update carries on.
#[derive(Debug, PartialEq)]
pub(crate) struct Trailer {
    prev: usize,
    stream: bool,
    size: u64,
    /// The file is encrypted: what is added to it would be read with another key.
    pub(crate) encrypted: bool,
    /// ` /Root … /Info … /ID …`, as written, and /Encrypt when it is an object of its own.
    keep: Vec<u8>,
    /// /Encrypt when it is written in the trailer itself.
    encrypt: Option<Vec<u8>>,
}

impl Trailer {
    /// The first of `n` numbers no object of the file has, for those `update` is to add to it.
    pub(crate) fn room(&mut self, n: usize) -> Option<u32> {
        let first = u32::try_from(self.size).ok()?;
        self.size = u64::from(first.checked_add(u32::try_from(n).ok()?)?);
        Some(first)
    }
}

fn position(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

/// The trailer of the file's last section; `None` for an encrypted file, or one this cannot read.
pub(crate) fn trailer(data: &[u8]) -> Option<Trailer> {
    last_trailer(data).filter(|t| !t.encrypted)
}

/// `trailer`, also of an encrypted file.
pub(crate) fn last_trailer(data: &[u8]) -> Option<Trailer> {
    let tail = data.len().saturating_sub(4096);
    let at = tail + data[tail..].windows(9).rposition(|w| w == b"startxref")?;
    let n = lex::skip_white(data, at + 9);
    let prev = usize::try_from(lex::int(&data[n..lex::value_end(data, n)?])?).ok()?;
    let section = data.get(prev..)?;
    let (dict, stream) = if section.starts_with(b"xref") { (&section[position(section, b"trailer")? + 7..], false) } else { (&section[position(&section[..section.len().min(64)], b"obj")? + 3..], true) };
    let start = lex::skip_white(dict, 0);
    let dict = &dict[start..lex::value_end(dict, start)?];
    let encrypt = lex::get(dict, b"Encrypt");
    let inside = encrypt.filter(|e| lex::reference(e).is_none());
    lex::get(dict, b"Root")?;
    let size = lex::int(lex::get(dict, b"Size")?)?;
    let mut keep = Vec::new();
    for k in [&b"Root"[..], b"Info", b"ID", b"Encrypt"] {
        if let Some(v) = lex::get(dict, k).filter(|_| k != b"Encrypt" || inside.is_none()) {
            keep.extend_from_slice(b" /");
            keep.extend_from_slice(k);
            keep.push(b' ');
            keep.extend_from_slice(v);
        }
    }
    Some(Trailer { prev, stream, size, encrypted: encrypt.is_some(), keep, encrypt: inside.map(<[u8]>::to_vec) })
}

/// `data`, encrypted, with the /Encrypt of its trailer in an object of its own; `None` when it is
/// already, or there is none. PDFium (chromium/8206) gives the one of a trailer the wrong number in
/// the file it writes when the last object of `data` is one it leaves out: nothing in that file can
/// be read.
pub(crate) fn encrypt_apart(data: &[u8]) -> Option<Vec<u8>> {
    let t = last_trailer(data).filter(|t| t.encrypt.is_some())?;
    Some(update(data, &t, Vec::new()))
}

/// `data` with `objects` written again after it, in a section of the same kind as its last, and
/// `encrypt_apart`. In an encrypted file `objects` have no texts: they would need its key.
pub(crate) fn update(data: &[u8], t: &Trailer, mut objects: Vec<(ObjRef, Vec<u8>)>) -> Vec<u8> {
    let mut size = t.size;
    let mut keep = String::from_utf8_lossy(&t.keep).into_owned();
    if let Some(encrypt) = &t.encrypt {
        objects.push((ObjRef::new(u32::try_from(size).unwrap_or(u32::MAX - 2), 0), encrypt.clone()));
        keep += &format!(" /Encrypt {size} 0 R");
        size += 1;
    }
    objects.sort_by_key(|(r, _)| r.obj_number);
    let mut out = Vec::with_capacity(data.len() + 4096);
    out.extend_from_slice(data);
    out.push(b'\n');
    let mut at = Vec::new();
    for (r, body) in &objects {
        at.push((r.obj_number, r.gen_number.clamp(0, 65535) as u16, out.len()));
        out.extend_from_slice(format!("{} {} obj\n", r.obj_number, r.gen_number).as_bytes());
        out.extend_from_slice(body);
        out.extend_from_slice(b"\nendobj\n");
    }
    let xref = out.len();
    if t.stream {
        let n = u32::try_from(size).unwrap_or(u32::MAX - 1);
        at.push((n, 0, xref));
        let mut rows = Vec::new();
        for (_, g, off) in &at {
            rows.push(1);
            rows.extend_from_slice(&(*off as u32).to_be_bytes());
            rows.extend_from_slice(&g.to_be_bytes());
        }
        let index: Vec<String> = at.iter().map(|(n, ..)| format!("{n} 1")).collect();
        out.extend_from_slice(format!("{n} 0 obj\n<< /Type /XRef /W [1 4 2] /Index [{}] /Size {} /Prev {}{keep} /Length {} >>\nstream\n", index.join(" "), n + 1, t.prev, rows.len()).as_bytes());
        out.extend_from_slice(&rows);
        out.extend_from_slice(b"\nendstream\nendobj\n");
    } else {
        out.extend_from_slice(b"xref\n");
        for (n, g, off) in &at {
            out.extend_from_slice(format!("{n} 1\n{off:010} {g:05} n \n").as_bytes());
        }
        out.extend_from_slice(format!("trailer\n<< /Size {} /Prev {}{keep} >>\n", size, t.prev).as_bytes());
    }
    out.extend_from_slice(format!("startxref\n{xref}\n%%EOF\n").as_bytes());
    out
}

#[cfg(test)]
#[path = "layers_tests.rs"]
pub(crate) mod tests;
