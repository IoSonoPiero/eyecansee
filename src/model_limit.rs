//! The most triangles EyeCanSee reads in one 3D model, by format (D1, Piero 22/11/2026): what a
//! model may have so that reading it fits in the memory of the computer (`Builder::up_to`).
//! Reading a format in text takes far more memory than a binary one: at the peak, with the same
//! model of 7.2 million triangles (Linux, release build), a binary PLY took 155 bytes a triangle,
//! STL 300, GLB 335, 3MF 657, OBJ 706, a PLY in text 873; the caps keep the peak under about
//! 8 GB, half of a computer of 16 GB. Where a library reads the whole file before `Builder` sees
//! a triangle (OBJ, PLY in text, 3MF, STL in text), the triangles are counted first on the bytes
//! already read (`obj_triangles` and the others), and a file beyond its cap is not read at all.

/// The cap of one format: its triangles, and the format as the message names it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Limit {
    pub(crate) max: usize,
    /// The selector of the message's `$format`.
    pub(crate) format: &'static str,
}

/// The formats without a cap of their own: the CAD engine's (STEP, IGES, BREP), said as 3D
/// models.
pub(crate) const OTHER: Limit = Limit { max: crate::model::MAX_TRIANGLES, format: "other" };
/// The formats measured after D1 (22/11/2026: under 8 GB at the peak up to 20-55 million
/// triangles, `peak_live_d1`), at 20 million (Piero, 22/11/2026). Those read whole by their
/// library or parser before `Builder` sees a triangle (OFF, Collada, VRML, X3D, FBX) are said
/// without the why (`fluent`'s list in the message); 3DS, read part by part, with it.
pub(crate) const OFF: Limit = Limit { max: 20_000_000, format: "off" };
pub(crate) const COLLADA: Limit = Limit { max: 20_000_000, format: "collada" };
pub(crate) const VRML: Limit = Limit { max: 20_000_000, format: "vrml" };
pub(crate) const X3D: Limit = Limit { max: 20_000_000, format: "x3d" };
/// FBX, binary or in text: binary measured apart, 20.2-28.5 million triangles under 8 GB, so at
/// the same cap (Piero, 23/11/2026).
pub(crate) const FBX: Limit = Limit { max: 20_000_000, format: "fbx" };
pub(crate) const THREE_DS: Limit = Limit { max: 20_000_000, format: "three-ds" };
/// A .gltf; as a GLB, its triangles counted from the accessors before the data is read
/// (`model_gltf::triangles`, T5): said with the why.
pub(crate) const GLTF: Limit = Limit { max: 20_000_000, format: "gltf" };
/// AMF, its triangles counted before the XML is parsed (`xml_triangles`), said with the why; and
/// IFC, whose triangles its library makes before any is counted, without (Piero, 22/11/2026: no
/// check before the reading). Measured: 1261 and 942 bytes a triangle at the peak.
pub(crate) const AMF: Limit = Limit { max: 5_000_000, format: "amf" };
pub(crate) const IFC: Limit = Limit { max: 5_000_000, format: "ifc" };
pub(crate) const PLY_BINARY: Limit = Limit { max: 50_000_000, format: "ply-binary" };
/// A binary PLY whose header EyeCanSee's reader leaves to the parser of `ply-rs-bw` (rare: two
/// elements of the same name, types it does not know), which reads it whole first. Its triangles
/// cannot be counted before: the header is the one the reader did not understand, and the faces'
/// lists must be read to count them. Said without the why (Piero, 22/11/2026).
pub(crate) const PLY_BINARY_WHOLE: Limit = Limit { max: 50_000_000, format: "ply-binary-whole" };
pub(crate) const STL: Limit = Limit { max: 20_000_000, format: "stl" };
/// An STL in text, which stl_io reads whole first: the cap of the formats in text (Piero, 22/11/2026).
pub(crate) const STL_TEXT: Limit = Limit { max: 10_000_000, format: "stl-text" };
pub(crate) const GLB: Limit = Limit { max: 20_000_000, format: "glb" };
pub(crate) const OBJ: Limit = Limit { max: 10_000_000, format: "obj" };
pub(crate) const PLY_TEXT: Limit = Limit { max: 10_000_000, format: "ply-text" };
pub(crate) const THREE_MF: Limit = Limit { max: 10_000_000, format: "three-mf" };

/// The note of a model exported (`model_export::export_file`) into a file beyond the cap of its
/// new format (`of_export`): EyeCanSee will not open it (Piero, 22/11/2026).
pub(crate) const BEYOND_EXPORT: &str = "model-export-beyond";

/// The cap a file exported as `kind` is read back with: STL and PLY are written binary.
pub(crate) fn of_export(kind: crate::model_export::Kind) -> Limit {
    use crate::model_export::Kind;
    match kind {
        Kind::Stl => STL,
        Kind::Obj => OBJ,
        Kind::Ply => PLY_BINARY,
        Kind::Glb => GLB,
    }
}

/// Fluent id of the error, sent as `id\u{1}format max` (`said`).
pub const TOO_MANY: &str = "error-model-too-many-triangles";
/// Fluent id of the error of a point cloud (PLY), each point drawn as 4 triangles: sent as
/// `id\u{1}format points` (Piero, 22/11/2026: a message that speaks of points).
pub const TOO_MANY_POINTS: &str = "error-model-too-many-points";

/// The rarer refusals of a model or a drawing too large, sent as `id\u{1}max` (`too_many`): what
/// was counted went beyond `max`. Points and triangles brought by the parts (`Limit::offered`),
/// lines and points (`model_lines::fits`), parts repeated (`Builder::visit`, X3D's nodes), files
/// inlined (X3D), what a zip or a compressed file unpacks to (`model_3mf::Unpacked`, in MB and
/// in times its size), and a drawing's points, elements and blocks repeated (`cad`).
pub(crate) const OFFERED: &str = "error-model-too-many-offered";
pub(crate) const LINES: &str = "error-model-too-many-lines";
pub(crate) const PLACED: &str = "error-model-too-many-placed";
pub(crate) const INLINED: &str = "error-model-too-many-inlined";
pub(crate) const UNPACKED: &str = "error-model-unpacks-too-large";
pub(crate) const UNPACKED_TIMES: &str = "error-model-unpacks-too-many-times";
pub(crate) const DRAWING_POINTS: &str = "error-drawing-too-many-points";
pub(crate) const DRAWING_ENTITIES: &str = "error-drawing-too-many-entities";
pub(crate) const DRAWING_PLACED: &str = "error-drawing-too-many-placed";
/// A model refused before the cap of its triangles because its reading would take too much
/// memory (#181): the tree of its XML (`model_3mf::parse_xml`), the rows of a PLY read by the
/// parser (`model_ply`), the accessors of a glTF (`model_gltf::reading_fits`). Sent as `too_many`, its number for the log; said without it, as the
/// number counts nodes or rows, not what the user knows of the model.
pub(crate) const MEMORY: &str = "error-model-needs-too-much-memory";
/// A model whose parts, placed again and again, would take too long to read (`Builder::work`):
/// said without a number, as it counts bytes of the file, not what the user knows of the model.
pub(crate) const WORK: &str = "error-model-takes-too-long";
/// The rarer refusals said in millions (`said`); the others as their number is.
const IN_MILLIONS: [&str; 6] = [OFFERED, LINES, PLACED, DRAWING_POINTS, DRAWING_ENTITIES, DRAWING_PLACED];
const AS_IT_IS: [&str; 3] = [INLINED, UNPACKED, UNPACKED_TIMES];
/// A model not exported as GLB: its lengths, in 32 bits, hold 4 GB (`model_export::glb_lengths`).
pub(crate) const GLB_TOO_LARGE: &str = "error-model-glb-too-large";
/// The rarer refusals said without their number.
const WITHOUT_NUMBER: [&str; 3] = [MEMORY, WORK, GLB_TOO_LARGE];

/// The error `id` of a rarer refusal, beyond `max` (`OFFERED` and the others).
pub(crate) fn too_many(id: &str, max: impl std::fmt::Display) -> String {
    format!("{id}\u{1}{max}")
}

/// What the early count of a PLY in text gives: the triangles of its faces, or the points of a
/// cloud (`ply_text_count`).
#[derive(Debug, PartialEq)]
pub(crate) enum Count {
    Triangles(usize),
    Points(usize),
}

impl Default for Limit {
    fn default() -> Self {
        OTHER
    }
}

impl Limit {
    /// `n` triangles, refused beyond the cap.
    pub(crate) fn check(self, n: usize) -> Result<(), String> {
        if n > self.max { Err(self.error()) } else { Ok(()) }
    }

    pub(crate) fn error(self) -> String {
        format!("{TOO_MANY}\u{1}{} {}", self.format, self.max)
    }

    /// The points of a cloud, 4 triangles each (`model_ply::point_cloud`): measured in text,
    /// 1177 bytes a point at the peak against 857 a face with its points (22/11/2026).
    pub(crate) fn points(self) -> usize {
        self.max / 4
    }

    /// A cloud of `n` points, refused beyond `points`, with the error that speaks of points.
    pub(crate) fn check_points(self, n: usize) -> Result<(), String> {
        if n > self.points() { Err(format!("{TOO_MANY_POINTS}\u{1}{} {}", self.format, self.points())) } else { Ok(()) }
    }

    /// `check` or `check_points`, as the count says.
    pub(crate) fn check_count(self, count: Count) -> Result<(), String> {
        match count {
            Count::Triangles(n) => self.check(n),
            Count::Points(n) => self.check_points(n),
        }
    }

    /// Points and triangles the parts of one model may bring (`Builder::add_shiny`), kept or
    /// dropped: a triangle with its three points, as STL gives them. A part placed again and
    /// again counts at every placement, so that it cannot take forever or fill the memory even
    /// when its points are not used or its triangles are dropped.
    pub(crate) fn offered(self) -> usize {
        4 * self.max
    }
}

/// The sentence of the error `id` with its `detail` (`Limit::error`, `too_many`), or its few
/// words for the lists (`brief`); `None` for another error.
pub(crate) fn said(i18n: &crate::i18n::I18n, id: &str, detail: &str, brief: bool) -> Option<String> {
    if WITHOUT_NUMBER.contains(&id) {
        return Some(i18n.t(&if brief { format!("{id}-brief") } else { id.to_string() }));
    }
    let (format, max) = match id {
        _ if is_error(id) => detail.split_once(' ')?,
        _ if IN_MILLIONS.contains(&id) || AS_IT_IS.contains(&id) => ("", detail),
        _ => return None,
    };
    let max = max.parse::<usize>().ok()?;
    let max = match id {
        // In MB: whole GB said as GB ("2 GB").
        UNPACKED if max >= 1024 && max.is_multiple_of(1024) => format!("{} {}", max / 1024, i18n.t("unit-gb")),
        UNPACKED => format!("{max} {}", i18n.t("unit-mb")),
        _ if AS_IT_IS.contains(&id) => max.to_string(),
        _ => millions(i18n, max),
    };
    let id = if brief { format!("{id}-brief") } else { id.to_string() };
    Some(i18n.t_args(&id, &[("format", format), ("max", &max)]))
}

/// `n` in millions, with up to two decimals when there are some: 10, 2.5, 1.25 (2,5 and 1,25 in
/// Italian); a whole number stays a number, so that the message can say "1 milione".
fn millions(i18n: &crate::i18n::I18n, n: usize) -> String {
    let text = format!("{:.2}", n as f64 / 1e6);
    text.trim_end_matches('0').trim_end_matches('.').replace('.', &i18n.t("decimal-separator"))
}

/// Whether `id` is one of the errors of a cap of the triangles or the points (`said`).
pub(crate) fn is_error(id: &str) -> bool {
    id == TOO_MANY || id == TOO_MANY_POINTS
}

/// Whether `id` is one of the errors `said` says: a cap, or a rarer refusal (`too_many`).
pub(crate) fn is_said(id: &str) -> bool {
    is_error(id) || IN_MILLIONS.contains(&id) || AS_IT_IS.contains(&id) || WITHOUT_NUMBER.contains(&id)
}

/// The lines of a file in text, as `BufRead::lines` gives them (tobj, stl_io), split into words where
/// `str::split_whitespace` splits them: at a vertical tab and at the spaces of Unicode too. Counted
/// as one word, a line of those gave no triangle, and the file was read (audit 30/12, N56.3).
fn lines(bytes: &[u8]) -> impl Iterator<Item = impl Iterator<Item = &[u8]>> {
    bytes.split(|&b| b == b'\n').map(|l| {
        let text = if l.is_ascii() { None } else { std::str::from_utf8(l).ok() };
        let plain = if text.is_some() { &[][..] } else { l };
        let words = plain.split(|b| b.is_ascii_whitespace() || *b == 0x0B).filter(|w| !w.is_empty());
        words.chain(text.unwrap_or_default().split_whitespace().map(str::as_bytes))
    })
}

/// The triangles tobj makes of an OBJ: a fan of each face (`f`, and `l` of three points or more,
/// as tobj reads it) of n corners, n - 2. A face it cannot read fails the whole file, so this is
/// never more than what it gives.
pub(crate) fn obj_triangles(bytes: &[u8]) -> usize {
    lines(bytes)
        .map(|mut words| match words.next() {
            Some(b"f" | b"l") => words.count().saturating_sub(2),
            _ => 0,
        })
        .sum()
}

/// The triangles of an STL in text: one a facet.
pub(crate) fn stl_text_triangles(bytes: &[u8]) -> usize {
    lines(bytes).filter_map(|mut words| words.next()).filter(|w| *w == b"facet").count()
}

/// The triangles of a 3MF's or an AMF's model in XML: one a `<triangle>` element, with or without the
/// prefix of its namespace (`<m:triangle`); the `<triangles>` around them are not counted.
pub(crate) fn xml_triangles(text: &str) -> usize {
    let b = text.as_bytes();
    let tag = |&(at, word): &(usize, &str)| b.get(at + word.len()).is_some_and(|c| c.is_ascii_whitespace() || matches!(c, b'/' | b'>')) && opened(&b[..at]);
    text.match_indices("triangle").filter(tag).count()
}

/// Whether a tag's name starts after `before`: right after `<`, or after `<prefix:`.
fn opened(before: &[u8]) -> bool {
    match before.split_last() {
        Some((b'<', _)) => true,
        Some((b':', rest)) => {
            let prefix = rest.iter().rev().take_while(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-' | b'.')).count();
            prefix > 0 && rest[..rest.len() - prefix].ends_with(b"<")
        }
        _ => false,
    }
}

/// An element of a PLY's header: its name, its rows, and its properties (name, list or not,
/// whole numbers or not).
struct Element<'a> {
    name: &'a [u8],
    count: usize,
    props: Vec<(&'a [u8], bool, bool)>,
}

/// The elements of a PLY's header and where its rows start; `None` without `end_header`.
fn ply_header(bytes: &[u8]) -> Option<(Vec<Element<'_>>, usize)> {
    let end = bytes.windows(10).position(|w| w == b"end_header")?;
    let body = bytes[end..].iter().position(|&b| b == b'\n').map_or(bytes.len(), |n| end + n + 1);
    let whole = |t: &[u8]| !matches!(t, b"float" | b"float32" | b"double" | b"float64");
    let mut elements: Vec<Element> = Vec::new();
    for words in lines(&bytes[..end]) {
        let w: Vec<&[u8]> = words.collect();
        match w.as_slice() {
            [b"element", name, count] => elements.push(Element { name, count: std::str::from_utf8(count).ok()?.parse().ok()?, props: Vec::new() }),
            [b"property", b"list", _, t, name] => elements.last_mut()?.props.push((name, true, whole(t))),
            [b"property", t, name] => elements.last_mut()?.props.push((name, false, whole(t))),
            _ => {}
        }
    }
    Some((elements, body))
}

/// Where the property `name` is in a row: its word, when only single values come before it.
fn word_of(props: &[(&[u8], bool, bool)], name: &[u8]) -> Option<usize> {
    let k = props.iter().position(|p| p.0 == name)?;
    props[..k].iter().all(|p| !p.1).then_some(k)
}

/// The triangles the parser of a PLY in text gives (`model_ply::parsed`) and `Builder` keeps: a
/// fan of each face, without the triangles with a corner outside the points; without any, the
/// points with three finite coordinates (a cloud, `point_cloud`). Rows it cannot follow (a list
/// before the corners) stop the count there: the triangle strips are not counted either, so
/// this is never more than what it gives.
pub(crate) fn ply_text_count(bytes: &[u8]) -> Count {
    let Some((elements, body)) = ply_header(bytes) else { return Count::Triangles(0) };
    // Two elements of the same name: the parser keeps the last one, not counted.
    if elements.iter().enumerate().any(|(i, e)| elements[..i].iter().any(|o| o.name == e.name)) {
        return Count::Triangles(0);
    }
    let points = elements.iter().find(|e| e.name == b"vertex").map_or(0, |e| e.count);
    // As the parser takes the corners: `vertex_indices` when there is one, else `vertex_index`;
    // not a list of whole numbers, no triangle (`model_ply::list`).
    let corners_of = |e: &Element| {
        let name: &[u8] = if e.props.iter().any(|p| p.0 == b"vertex_indices") { b"vertex_indices" } else { b"vertex_index" };
        let listed = e.props.iter().find(|p| p.0 == name).is_some_and(|p| p.1 && p.2);
        listed.then(|| word_of(&e.props, name))
    };
    // A cloud only without faces that could have triangles, nor strips: the points' numbers are
    // read only then.
    let cloud = !elements.iter().any(|e| e.count > 0 && (e.name == b"tristrips" || e.name == b"face" && corners_of(e).is_some()));
    let mut rows = lines(&bytes[body..]).map(|w| w.collect::<Vec<_>>());
    let (mut faces, mut finite) = (0usize, 0usize);
    for e in &elements {
        let corners = corners_of(e);
        let xyz = [b"x" as &[u8], b"y", b"z"].map(|n| word_of(&e.props, n).filter(|&k| !e.props[k].1));
        for _ in 0..e.count {
            let Some(row) = rows.next() else { break };
            match (e.name, corners) {
                (b"face", Some(Some(k))) => match fan(&row, k, points) {
                    Some(n) => faces = faces.saturating_add(n),
                    None => return Count::Triangles(faces),
                },
                (b"face", Some(None)) => return Count::Triangles(faces),
                (b"vertex", _) if cloud => {
                    let number = |k: Option<usize>| k.and_then(|k| std::str::from_utf8(row.get(k)?).ok()?.parse::<f32>().ok()).is_some_and(f32::is_finite);
                    finite += usize::from(xyz.into_iter().all(number));
                }
                _ => {}
            }
        }
    }
    if cloud { Count::Points(finite) } else { Count::Triangles(faces) }
}

/// The triangles of the fan of a face whose corners' count is the word `k` of `row`, those with
/// every corner among the `points`; `None` when the row is not one the parser reads.
fn fan(row: &[&[u8]], k: usize, points: usize) -> Option<usize> {
    let n: usize = std::str::from_utf8(row.get(k)?).ok()?.parse().ok()?;
    let inside: Vec<bool> = row.get(k + 1..k + 1 + n)?.iter().map(|w| std::str::from_utf8(w).ok().and_then(|w| w.parse::<i64>().ok()).is_some_and(|v| (0..points as i64).contains(&v))).collect();
    Some((1..n.saturating_sub(1)).filter(|&i| inside[0] && inside[i] && inside[i + 1]).count())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::I18n;

    /// D1s (Piero, 4/12/2026, measured with the CAD engine): STEP, IGES and BREP, the drawings of
    /// the CAD engine (`occt::from_file`, the default cap), take 525 to 2385 bytes and 6 to 45 µs
    /// a triangle, so they are held to 5 million triangles, not 50: a drawing above is refused.
    #[test]
    fn cad_engine_cap_d1s() {
        assert_eq!(Limit::default(), OTHER);
        assert!(OTHER.check(5_000_000).is_ok());
        assert_eq!(OTHER.check(5_000_001), Err(OTHER.error()), "a drawing above 5 million triangles taken");
    }

    /// D1 (Piero, 22/11/2026): the caps by format.
    #[test]
    fn caps_by_format_d1() {
        assert_eq!([PLY_BINARY, STL, GLB, OBJ, PLY_TEXT, STL_TEXT, THREE_MF, OTHER].map(|l| l.max), [50_000_000, 20_000_000, 20_000_000, 10_000_000, 10_000_000, 10_000_000, 10_000_000, 5_000_000]);
        // The formats measured after D1 (Piero, 22/11/2026).
        assert_eq!([OFF, COLLADA, VRML, X3D, FBX, THREE_DS, GLTF].map(|l| l.max), [20_000_000; 7]);
        assert_eq!([AMF, IFC].map(|l| l.max), [5_000_000, 5_000_000]);
        let (en, it) = (I18n::new("en"), I18n::new("it"));
        assert_eq!(en.load_error(&IFC.error()).lines().nth(1), Some("EyeCanSee opens IFC files with up to 5 million triangles."));
        assert_eq!(en.load_error(&THREE_DS.error()).lines().nth(1), Some("EyeCanSee opens 3DS files with up to 20 million triangles, so as not to fill the computer's memory."));
        assert_eq!(it.load_error(&GLTF.error()).lines().nth(1), Some("EyeCanSee apre i file glTF fino a 20 milioni di triangoli, per non riempire la memoria del computer."));
        assert_eq!(it.load_error(&COLLADA.error()).lines().nth(1), Some("EyeCanSee apre i file Collada fino a 20 milioni di triangoli."));
    }

    /// `n` + 2 corners of one face, `first` to `first` + 2 over and over: `n` triangles in a fan,
    /// about 2 bytes a triangle (a file of 7 GB of reading for 10 million triangles otherwise).
    fn corners(n: usize, first: usize) -> String {
        let mut s = String::with_capacity((n + 2) * 2);
        for i in 0..n + 2 {
            s.push_str(&(first + i % 3).to_string());
            s.push(' ');
        }
        s
    }

    /// The error of `r` if it is one, else how many triangles were read (not the whole mesh).
    fn refused(r: Result<crate::model::Mesh, String>) -> Result<String, usize> {
        r.map(|m| m.tris.len()).map_or_else(Ok, Err)
    }

    /// D1's cap of the formats in text, written out: the files below are made with it, not with
    /// the constants, so that they stay of this size whatever the constants say.
    const TEXT_CAP: usize = 10_000_000;

    /// The corners of the files below: too far to be drawn, so that a reading that goes to the
    /// end drops every triangle at once (`Builder::finish`) instead of working out the normals of
    /// ten million triangles around one point; a count before the reading refuses the file all
    /// the same.
    const FAR: &str = "1e39 0 0\n1e39 1 0\n1e39 0 1\n";

    /// An OBJ of one triangle more than its cap is refused, with the error of the cap.
    #[test]
    fn obj_over_its_cap_d1() {
        let obj = format!("{}f {}\n", FAR.lines().map(|l| format!("v {l}\n")).collect::<String>(), corners(TEXT_CAP + 1, 1));
        assert_eq!(refused(crate::model::parse(obj.as_bytes(), "a.obj")), Ok(OBJ.error()));
    }

    /// A PLY in text of one triangle more than its cap, the same.
    #[test]
    fn ply_text_over_its_cap_d1() {
        let n = TEXT_CAP + 1;
        let head = "ply\nformat ascii 1.0\nelement vertex 3\nproperty float x\nproperty float y\nproperty float z\nelement face 1\nproperty list uint uint vertex_indices\nend_header\n";
        let ply = format!("{head}{FAR}{} {}\n", n + 2, corners(n, 0));
        assert_eq!(refused(crate::model::parse(ply.as_bytes(), "a.ply")), Ok(PLY_TEXT.error()));
    }

    /// A point cloud in a PLY in text of one point more than 2.5 million (10 million triangles,
    /// 4 a point) is refused with an error of its own, which speaks of points (Piero, 22/11/2026).
    #[test]
    fn cloud_in_text_over_its_cap_d1() {
        let n = 2_500_001;
        let mut ply = format!("ply\nformat ascii 1.0\nelement vertex {n}\nproperty float x\nproperty float y\nproperty float z\nend_header\n");
        for i in 0..n {
            ply.push_str(&format!("{i} 0 0\n"));
        }
        let e = refused(crate::model::parse(ply.as_bytes(), "a.ply")).unwrap();
        assert_eq!(e, "error-model-too-many-points\u{1}ply-text 2500000");
        assert_eq!(I18n::new("en").load_error(&e), "The point cloud has more than 2.5 million points.\nEyeCanSee opens text PLY files with up to 2.5 million points, so as not to fill the computer's memory.");
        assert_eq!(I18n::new("it").load_error(&e), "La nuvola di punti ha più di 2,5 milioni di punti.\nEyeCanSee apre i file PLY in testo fino a 2,5 milioni di punti, per non riempire la memoria del computer.");
        assert_eq!(I18n::new("en").brief_load(&e).as_deref(), Some("more than 2.5 million points"));
        assert_eq!(I18n::new("it").brief_load(&e).as_deref(), Some("più di 2,5 milioni di punti"));
    }

    /// An STL in text of one facet more than 10 million, the cap of the formats in text (Piero,
    /// 22/11/2026), is refused by its early count, said as a text STL file; the facets are bare,
    /// about 6 bytes each, as the count reads only the first word of each line.
    #[test]
    fn stl_text_over_its_cap_d1() {
        let mut stl = String::with_capacity(6 * (TEXT_CAP + 2));
        stl.push_str("solid a\n");
        for _ in 0..=TEXT_CAP {
            stl.push_str("facet\n");
        }
        let e = refused(crate::model::parse(stl.as_bytes(), "a.stl")).unwrap();
        assert_eq!(e, "error-model-too-many-triangles\u{1}stl-text 10000000");
        assert_eq!(I18n::new("en").load_error(&e).lines().nth(1), Some("EyeCanSee opens text STL files with up to 10 million triangles, so as not to fill the computer's memory."));
        assert_eq!(I18n::new("it").load_error(&e).lines().nth(1), Some("EyeCanSee apre i file STL in testo fino a 10 milioni di triangoli, per non riempire la memoria del computer."));
    }

    /// The formats not named by D1, measured (22/11/2026), at 20 million (Piero, 22/11/2026):
    /// an X3D extrusion of 1000 section points along 25 001 spine points would make 50 million
    /// triangles, refused before they are made with X3D's cap, said as a 3D model's.
    #[test]
    fn x3d_at_20_million_d1() {
        let section: String = (0..1000).map(|i| format!("{} {} ", i % 7, i % 5)).collect();
        let spine: String = (0..25_001).map(|i| format!("0 {i} 0 ")).collect();
        let x3d = format!(r#"<X3D><Scene><Shape><Extrusion crossSection="{section}" spine="{spine}"/></Shape></Scene></X3D>"#);
        let e = refused(crate::model::parse(x3d.as_bytes(), "a.x3d")).unwrap();
        assert_eq!(e, "error-model-too-many-triangles\u{1}x3d 20000000");
        assert_eq!(I18n::new("en").load_error(&e).lines().nth(1), Some("EyeCanSee opens X3D files with up to 20 million triangles."));
    }

    /// The formats read whole before their cap is met name the format, without the why: the
    /// cap does not keep the reading from filling the memory there (Piero, 22/11/2026).
    #[test]
    fn read_whole_named_without_why_t1() {
        let (en, it) = (I18n::new("en"), I18n::new("it"));
        let line = |i18n: &I18n, format: &str, max: usize| i18n.load_error(&format!("{TOO_MANY}\u{1}{format} {max}")).lines().nth(1).unwrap().to_string();
        for (format, max, english, italian) in [
            ("off", 20, "OFF files", "i file OFF"),
            ("collada", 20, "Collada files", "i file Collada"),
            ("vrml", 20, "VRML files", "i file VRML"),
            ("x3d", 20, "X3D files", "i file X3D"),
            ("fbx", 20, "FBX files", "i file FBX"),
            ("ifc", 5, "IFC files", "i file IFC"),
        ] {
            assert_eq!(line(&en, format, max * 1_000_000), format!("EyeCanSee opens {english} with up to {max} million triangles."));
            assert_eq!(line(&it, format, max * 1_000_000), format!("EyeCanSee apre {italian} fino a {max} milioni di triangoli."));
        }
        // AMF, counted before it is read (Piero, 22/11/2026), 3DS, read part by part, and glTF
        // and GLB, counted from their accessors (T5): the why.
        assert_eq!(line(&en, "glb", 20_000_000), "EyeCanSee opens GLB files with up to 20 million triangles, so as not to fill the computer's memory.");
        assert_eq!(line(&en, "amf", 5_000_000), "EyeCanSee opens AMF files with up to 5 million triangles, so as not to fill the computer's memory.");
        assert_eq!(line(&it, "amf", 5_000_000), "EyeCanSee apre i file AMF fino a 5 milioni di triangoli, per non riempire la memoria del computer.");
        assert_eq!(line(&en, "three-ds", 20_000_000), "EyeCanSee opens 3DS files with up to 20 million triangles, so as not to fill the computer's memory.");
    }

    /// An AMF of one triangle more than 5 million (Piero, 22/11/2026) is refused by the count
    /// before its XML is parsed; the triangles are bare, 11 bytes each.
    #[test]
    fn amf_over_its_cap_t3() {
        let n = 5_000_001;
        let mut amf = String::with_capacity(11 * n + 100);
        amf.push_str(r#"<amf><object id="0"><mesh><vertices/><volume>"#);
        for _ in 0..n {
            amf.push_str("<triangle/>");
        }
        amf.push_str("</volume></mesh></object></amf>");
        let e = refused(crate::model::parse(amf.as_bytes(), "a.amf")).unwrap();
        assert_eq!(e, "error-model-too-many-triangles\u{1}amf 5000000");
    }

    /// The error said in the viewer, in the lists of Export and Convert (a few words, and the
    /// whole sentence), and in a message window, in English and in Italian.
    #[test]
    fn said_where_the_model_does_not_open_d1() {
        let e = OBJ.error();
        let en = I18n::new("en");
        let said = "The model has more than 10 million triangles.\nEyeCanSee opens OBJ files with up to 10 million triangles, so as not to fill the computer's memory.";
        assert_eq!(en.load_error(&e), said);
        assert_eq!(en.cannot_load("a.obj", &e), format!("Cannot open a.obj\n{said}"));
        assert_eq!(en.brief_load(&e).as_deref(), Some("more than 10 million triangles"));
        let (line, _) = crate::batch_summary::item(&en, crate::fault::NOT_OPENED, &format!("a.obj\u{1}{e}"), false);
        assert_eq!(line, crate::save_dialogs::md(&format!("Cannot open a.obj: {}", said.replace('\n', " "))));
        // Not taken for a picture too large for the memory (`error_bar`), and given back as it is
        // by the CAD engine's wrapper (`occt::from_file`), as the loader and the thumbnails call it.
        assert_eq!(crate::view_memory::need_of(&e), None);
        assert_eq!(crate::occt::from_file(None, || OBJ.check(OBJ.max + 1)), Err(e.clone()));
        let (id, detail) = e.split_once('\u{1}').unwrap();
        assert_eq!(en.error_md(id, detail), crate::save_dialogs::md(said));
        let it = I18n::new("it");
        assert_eq!(it.load_error(&PLY_TEXT.error()), "Il modello ha più di 10 milioni di triangoli.\nEyeCanSee apre i file PLY in testo fino a 10 milioni di triangoli, per non riempire la memoria del computer.");
        assert_eq!(it.load_error(&OTHER.error()), "Il modello ha più di 5 milioni di triangoli.\nEyeCanSee apre i modelli 3D fino a 5 milioni di triangoli.");
        assert_eq!(it.brief_load(&STL.error()).as_deref(), Some("più di 20 milioni di triangoli"));
        // The formats read whole before the cap is met (AMF, Collada, X3D…): without the why, which
        // would be true only in part (Piero, 22/11/2026).
        assert_eq!(en.load_error(&OTHER.error()), "The model has more than 5 million triangles.\nEyeCanSee opens 3D models with up to 5 million triangles.");
        assert_eq!(en.load_error(&PLY_TEXT.error()).lines().nth(1), Some("EyeCanSee opens text PLY files with up to 10 million triangles, so as not to fill the computer's memory."));
        assert_eq!(en.brief_load(&OTHER.error()).as_deref(), Some("more than 5 million triangles"));
        assert_eq!(en.load_error(&GLB.error()).lines().nth(1), Some("EyeCanSee opens GLB files with up to 20 million triangles, so as not to fill the computer's memory."));
    }

    /// The rarer refusals of a model or a drawing too large are said in the language of the
    /// program, as the caps of the triangles: in the viewer and, in a few words, in the lists.
    #[test]
    fn rare_refusals_translated_d1() {
        let (en, it) = (I18n::new("en"), I18n::new("it"));
        let both = |e: &str| (en.load_error(e), it.load_error(e), en.brief_load(e), it.brief_load(e));
        let lines = crate::model_lines::fits(usize::MAX, OBJ).unwrap_err();
        assert_eq!(both(&lines).0, "The model has more than 1.25 million lines and points, too many to open.");
        assert_eq!(both(&lines).1, "Il modello ha più di 1,25 milioni di linee e punti, troppi per aprirlo.");
        assert_eq!(both(&lines).2.as_deref(), Some("more than 1.25 million lines and points"));
        assert_eq!(both(&lines).3.as_deref(), Some("più di 1,25 milioni di linee e punti"));
        let mut b = crate::model::Builder::default();
        let placed = (0..=crate::model::MAX_VISITS).find_map(|_| b.visit().err()).unwrap();
        assert_eq!(both(&placed).0, "The model repeats its parts more than 1 million times, too many to open.");
        assert_eq!(both(&placed).1, "Il modello ripete le sue parti più di 1 milione di volte, troppe per aprirlo.");
        assert_eq!(both(&placed).3.as_deref(), Some("parti ripetute più di 1 milione di volte"));
        // A binary PLY that names more points than it may bring, refused before they are read
        // (with a face: without, a cloud, refused for its points first).
        let ply = b"ply\nformat binary_little_endian 1.0\nelement vertex 200000001\nproperty float x\nproperty float y\nproperty float z\nelement face 1\nproperty list uchar int vertex_indices\nend_header\n";
        let offered = refused(crate::model::parse(ply, "a.ply")).unwrap();
        assert_eq!(both(&offered).0, "The model has more than 200 million points and triangles, too many to open.");
        assert_eq!(both(&offered).1, "Il modello ha più di 200 milioni di punti e triangoli, troppi per aprirlo.");
        let big = crate::model_3mf::Unpacked::with(0, crate::model_3mf::MAX_UNPACKED, u64::MAX).spend(u64::MAX).unwrap_err();
        assert_eq!(both(&big).0, "Unpacked, the file would take more than 2 GB, too much to open.");
        assert_eq!(both(&big).1, "Decompresso, il file occuperebbe più di 2 GB, troppo per aprirlo.");
        // A limit that is not whole GB is said in MB.
        let mb = crate::model_3mf::Unpacked::new(1500 << 20).spend(u64::MAX).unwrap_err();
        assert_eq!(both(&mb).0, "Unpacked, the file would take more than 1500 MB, too much to open.");
        assert_eq!(both(&mb).1, "Decompresso, il file occuperebbe più di 1500 MB, troppo per aprirlo.");
        let ratio = crate::model_3mf::Unpacked::with(1000, crate::model_3mf::MAX_UNPACKED, 0).spend(1 << 20).unwrap_err();
        assert_eq!(both(&ratio).0, "Unpacked, the file would be more than 100 times larger, too much to open.");
        assert_eq!(both(&ratio).3.as_deref(), Some("decompresso, più di 100 volte più grande"));
        // One INSERT of a block in 1001 rows and columns: more than a million placed.
        let block = "0\nSECTION\n2\nBLOCKS\n0\nBLOCK\n8\n0\n2\nK\n70\n0\n10\n0\n20\n0\n30\n0\n3\nK\n0\nTEXT\n8\n0\n10\n0\n20\n0\n30\n0\n40\n1\n1\nA\n0\nENDBLK\n8\n0\n0\nENDSEC\n";
        let dxf = format!("{block}0\nSECTION\n2\nENTITIES\n0\nINSERT\n8\n0\n2\nK\n10\n0\n20\n0\n30\n0\n70\n1001\n71\n1001\n44\n2\n45\n2\n0\nENDSEC\n0\nEOF\n");
        let blocks = crate::cad::read(dxf.as_bytes(), "a.dxf").map(|_| ()).unwrap_err();
        assert_eq!(both(&blocks).0, "The drawing repeats its blocks more than 1 million times, too many to open.");
        assert_eq!(both(&blocks).1, "Il disegno ripete i suoi blocchi più di 1 milione di volte, troppe per aprirlo.");
        assert_eq!(both(&blocks).2.as_deref(), Some("blocks repeated more than 1 million times"));
        // Every one of them has its sentence and its few words in both languages.
        for id in IN_MILLIONS.iter().chain(&AS_IT_IS) {
            let (full_en, full_it, brief_en, brief_it) = both(&too_many(id, 20_000_000));
            for text in [full_en, full_it, brief_en.unwrap(), brief_it.unwrap()] {
                assert!(text.contains("20") && !text.contains("error-") && !text.contains('{'), "{id}: {text}");
            }
        }
        let inlined = both(&too_many(INLINED, 1000));
        assert_eq!((inlined.0.as_str(), inlined.1.as_str()), ("The model includes other files more than 1000 times, too many to open.", "Il modello include altri file più di 1000 volte, troppe per aprirlo."));
        // Audit 27/11, D.6: said without its number of bytes.
        let work = both(&too_many(WORK, 1 << 30));
        assert_eq!((work.0.as_str(), work.1.as_str()), ("The model repeats its parts so many times that it would take too long to open.", "Il modello ripete le sue parti così tante volte che aprirlo richiederebbe troppo tempo."));
        assert_eq!((work.2.as_deref(), work.3.as_deref()), (Some("parts repeated too many times"), Some("parti ripetute troppe volte")));
        assert_eq!(both(&too_many(DRAWING_POINTS, crate::cad::MAX_POINTS)).1, "Il disegno ha più di 20 milioni di punti, troppi per aprirlo.");
        assert_eq!(both(&too_many(DRAWING_ENTITIES, crate::cad::MAX_POINTS)).0, "The drawing has more than 20 million elements, too many to open.");
    }

    /// The files refused before the cap of their triangles because reading them would take too
    /// much memory (#181: the tree of the XML of a 3MF or an AMF, the rows of a PLY read by the
    /// parser) are said so, without a number: "more than 90 million points and triangles" was
    /// said of a 3MF of 9 million triangles.
    #[test]
    fn memory_refusals_said() {
        let (en, it) = (I18n::new("en"), I18n::new("it"));
        let both = |e: &str| (en.load_error(e), it.load_error(e), en.brief_load(e), it.brief_load(e));
        let said = (
            "The file would take too much memory to open.".to_string(),
            "Per aprire il file servirebbe troppa memoria.".to_string(),
            Some("too much memory to open".to_string()),
            Some("troppa memoria per aprirlo".to_string()),
        );
        // Scaled: a cap of 1000 triangles, so 9000 nodes for a 3MF and 30 000 for an AMF.
        let model = |n: usize| format!("<model><resources><object id=\"1\"><mesh><vertices>{}</vertices></mesh></object></resources></model>", "<vertex/>".repeat(n));
        for (format, n) in [("three-mf", 10_000), ("amf", 31_000)] {
            let e = crate::model_3mf::parse_xml(&model(n), Limit { max: 1000, format }).map(|_| ()).unwrap_err();
            assert_eq!(both(&e), said, "{format}");
        }
        // A PLY in text whose 5 million triangles have three points each: 20 million rows and
        // one, beyond what the parser may hold (header alone).
        let ply = b"ply\nformat ascii 1.0\nelement vertex 15000001\nproperty float x\nproperty float y\nproperty float z\nelement face 5000000\nproperty list uchar int vertex_indices\nend_header\n";
        let e = refused(crate::model::parse(ply, "a.ply")).unwrap();
        assert_eq!(both(&e), said, "ply");
        let (id, detail) = e.split_once('\u{1}').unwrap();
        assert_eq!(en.error_md(id, detail), crate::save_dialogs::md(&said.0));
    }

    /// The early counts give what the readers give, on small files of every kind they count.
    #[test]
    fn counted_as_read_d1() {
        let tris = |bytes: &[u8], name: &str| crate::model::parse(bytes, name).map(|m| m.tris.len());
        // Triangle, quad, a line of two points (left out), "l" of three (a triangle for tobj), a
        // pentagon with tabs and CRLF, a comment.
        let obj = b"v 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nv 0 2 0\n# f 1 2 3\nf 1 2 3\nf 1 2 3 4\r\nl 1 2\nl 1 2 3\n  f\t1 2 3 4 5\r\n";
        assert_eq!(obj_triangles(obj), 7);
        assert_eq!(tris(obj, "a.obj"), Ok(7));
        let facet = "facet normal 0 0 1\n outer loop\n  vertex 0 0 0\n  vertex 1 0 0\n  vertex 0 1 0\n endloop\nendfacet\n";
        let stl = format!("solid a\n{facet}  {facet}endsolid a\n");
        assert_eq!(stl_text_triangles(stl.as_bytes()), 2);
        assert_eq!(tris(stl.as_bytes(), "a.stl"), Ok(2));
        // A quad and a triangle, after a property of the faces; corners as floats are not read.
        let head = "ply\nformat ascii 1.0\ncomment made by hand\nelement vertex 4\nproperty float x\nproperty float y\nproperty float z\nelement face 2\nproperty uchar flags\nproperty list uchar int vertex_indices\nend_header\n";
        let ply = format!("{head}0 0 0\n1 0 0\n1 1 0\n0 1 0\n0 4 0 1 2 3\n0 3 0 1 2\n");
        assert_eq!(ply_text_count(ply.as_bytes()), Count::Triangles(3));
        assert_eq!(tris(ply.as_bytes(), "a.ply"), Ok(3));
        // A corner outside the points drops the triangles of the fan that use it, as Builder does.
        let outside = ply.replace("0 4 0 1 2 3\n", "0 4 0 1 2 9\n");
        assert_eq!(ply_text_count(outside.as_bytes()), Count::Triangles(2));
        assert_eq!(tris(outside.as_bytes(), "a.ply"), Ok(2));
        let floats = ply.replace("list uchar int", "list uchar float");
        assert_eq!(ply_text_count(floats.as_bytes()), Count::Points(4));
        // A cloud: 4 triangles a point, the point too far to be drawn left out.
        let cloud = "ply\nformat ascii 1.0\nelement vertex 3\nproperty float x\nproperty float y\nproperty float z\nend_header\n0 0 0\n1 0 0\n1e39 1 0\n";
        assert_eq!(ply_text_count(cloud.as_bytes()), Count::Points(2));
        assert_eq!(tris(cloud.as_bytes(), "a.ply"), Ok(8));
        let xml = r#"<model xmlns:m="x"><resources><object id="1"><mesh><vertices/><triangles><triangle v1="0" v2="1" v3="2"/><m:triangle v1="0" v2="1" v3="2"></m:triangle>
            <triangle
            v1="0" v2="1" v3="2"/></triangles></mesh><trianglesets/></object></resources><!-- a triangle --></model>"#;
        assert_eq!(xml_triangles(xml), 3);
    }

    /// Audit 30/12, N56.3: words apart by what the libraries take for a space and the count did not
    /// (a vertical tab, a space of Unicode): counted as none, the file was read whole whatever its
    /// triangles. Also in an OBJ that is not in UTF-8, where the byte A0 is such a space.
    #[test]
    fn counted_with_every_space_the_libraries_take() {
        let tris = |bytes: &[u8], name: &str| crate::model::parse(bytes, name).map(|m| m.tris.len());
        let points = "v 0 0 0\nv 1 0 0\nv 0 1 0\n";
        for space in ["\u{b}", "\u{a0}", "\u{2003}", "\u{3000}"] {
            let obj = format!("{points}f{}\n", [1, 2, 3].map(|v| format!("{space}{v}")).concat());
            assert_eq!((obj_triangles(obj.as_bytes()), tris(obj.as_bytes(), "a.obj")), (1, Ok(1)), "{space:?}");
            let stl = format!("solid a\n{space}facet{space}normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendloop\nendfacet\nendsolid a\n");
            assert_eq!((stl_text_triangles(stl.as_bytes()), tris(stl.as_bytes(), "a.stl")), (1, Ok(1)), "{space:?}");
        }
        let latin = [points.as_bytes(), b"f\xa01\xa02\xa03\n"].concat();
        assert_eq!((obj_triangles(crate::model::utf8(&latin).as_bytes()), tris(&latin, "a.obj")), (1, Ok(1)));
    }

    /// Builder refuses one triangle beyond the cap it was given, with that cap's error.
    #[test]
    fn builder_up_to_its_cap_d1() {
        let small = Limit { max: 2, format: "obj" };
        let mut b = crate::model::Builder::up_to(small);
        assert_eq!(b.add(vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]], [[0, 1, 2]; 2], |_| None), Ok(()));
        assert_eq!(b.add(vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]], [[0, 1, 2]], |_| None), Err(small.error()));
        assert_eq!(OBJ.check(OBJ.max), Ok(()));
        assert_eq!(OBJ.check(OBJ.max + 1), Err(OBJ.error()));
        assert_eq!(PLY_BINARY.check_points(12_500_000), Ok(()));
        assert_eq!(PLY_BINARY.check_points(12_500_001), Err("error-model-too-many-points\u{1}ply-binary 12500000".into()));
        assert_eq!(I18n::new("it").load_error(&PLY_BINARY.check_points(12_500_001).unwrap_err()).lines().nth(1), Some("EyeCanSee apre i file PLY binari fino a 12,5 milioni di punti, per non riempire la memoria del computer."));
    }

    /// D1, for the formats without a cap of their own: the model in `EYECANSEE_PROBE` read as the
    /// viewer reads it, the files next to it from its folder, with the peak of the whole process
    /// (VmHWM, the file included) and the time. One file a process, in a release build, alone,
    /// under a ceiling on the memory (`systemd-run --user --scope -p MemoryMax=4G`):
    /// `EYECANSEE_PROBE=m.dae cargo test --release peak_live_d1 -- --ignored --nocapture`.
    #[test]
    #[ignore = "a measure: one model a process, EYECANSEE_PROBE, in --release"]
    #[cfg(target_os = "linux")]
    fn peak_live_d1() {
        let path = std::env::var("EYECANSEE_PROBE").expect("EYECANSEE_PROBE");
        let path = std::path::PathBuf::from(path);
        let dir = path.parent().unwrap().to_path_buf();
        let bytes = std::fs::read(&path).unwrap();
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let sibling = |n: &str| std::fs::read(dir.join(n)).ok();
        let t = std::time::Instant::now();
        // `EYECANSEE_PROBE_COUNT=1`: only the early count of the triangles of an XML (AMF).
        let r = if std::env::var("EYECANSEE_PROBE_COUNT").is_ok() {
            Ok(xml_triangles(&crate::model_3mf::text(&bytes)))
        } else {
            crate::model::parse_with(&bytes, &name, &sibling).map(|m| m.tris.len())
        };
        let took = t.elapsed();
        let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
        let kb = status.lines().find(|l| l.starts_with("VmHWM:")).and_then(|l| l.split_whitespace().nth(1)?.parse::<u64>().ok()).unwrap_or(0);
        println!("RESULT {name} {r:?} file {} MB, peak {} MB, read in {:.2} s", bytes.len() >> 20, kb >> 10, took.as_secs_f64());
    }

    /// The time of the early count against the whole reading, three rounds each, of the models in
    /// text named by `EYECANSEE_COUNT_FILES` (paths apart by `:`). In a release build:
    /// `cargo test --release count_time_live -- --ignored --nocapture`.
    #[test]
    #[ignore = "a measure: EYECANSEE_COUNT_FILES, in --release"]
    fn count_time_live() {
        for path in std::env::var("EYECANSEE_COUNT_FILES").expect("EYECANSEE_COUNT_FILES").split(':').filter(|p| !p.is_empty()) {
            let bytes = std::fs::read(path).unwrap();
            for _ in 0..3 {
                let t = std::time::Instant::now();
                let n = match path.rsplit('.').next() {
                    Some("obj") => obj_triangles(&bytes),
                    Some("stl") => stl_text_triangles(&bytes),
                    _ => match ply_text_count(&bytes) {
                        Count::Triangles(n) | Count::Points(n) => n,
                    },
                };
                let count = t.elapsed();
                let t = std::time::Instant::now();
                let read = crate::model::parse(&bytes, path).map(|m| m.tris.len());
                println!("{path}: {} MB, counted {n} in {count:.2?}, read {read:?} in {:.2?}", bytes.len() >> 20, t.elapsed());
            }
        }
    }
}
