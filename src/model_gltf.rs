//! glTF 2.0 (GLB, and .gltf with its data inside or in the files next to it): the default
//! scene's nodes with their matrices, every primitive (triangles, strips, fans; lines and points
//! as thin solids), base colours, vertex colours, the pictures of the base colours and the
//! rest of the material (metal, roughness, bumps, occlusion, glow) with the vertices' normals.

use std::collections::{HashMap, HashSet};

use base64::Engine;

use crate::model::{Builder, IDENTITY, Mat4, Mesh, Sibling, Surface, apply, average, mul};

/// What a glTF that cannot be read needs, said plainly: version 1.0.
fn gltf_error(e: String) -> String {
    if e.contains("expected a sequence") {
        // glTF 1.0 keeps its parts in maps by name, 2.0 in lists.
        "glTF 1.0 is not supported (only glTF 2.0)".into()
    } else {
        e
    }
}

/// Fluent id of a .gltf whose data file next to it cannot be read (#178), sent as
/// `id\u{1}name` (`I18n::load_error`).
pub const MISSING_BIN: &str = "error-gltf-bin-missing";
/// Fluent id of a .gltf whose data file is out of its folder or on the internet, which is
/// never read (`model::sibling_path`), sent as `id\u{1}name`.
pub const OUTSIDE_BIN: &str = "error-gltf-bin-outside";
/// Fluent id of a glTF whose data written inside it (base64) cannot be decoded, sent as `id\u{1}`.
pub const DAMAGED_INSIDE: &str = "error-gltf-data-damaged";
/// Fluent id of a GLB without its block of data (chunk BIN), sent as `id\u{1}`.
pub const INCOMPLETE: &str = "error-glb-incomplete";
/// Fluent id of a GLB cut short whose whole length cannot be told (`cut`), sent as `id\u{1}`.
pub const CUT: &str = "error-glb-cut";
/// Fluent id of a GLB cut short with the length its header gives and the file's, in bytes, sent
/// as `id\u{1}declared actual` (`cut`) and said as sizes by `cut_text`.
pub const CUT_SIZES: &str = "error-glb-cut-sizes";
/// The ids above: the ones with a name first.
const ERRORS: [&str; 6] = [MISSING_BIN, OUTSIDE_BIN, DAMAGED_INSIDE, INCOMPLETE, CUT, CUT_SIZES];
/// A length above this in a GLB's header is not believed: what EyeCanSee reads of a model in all
/// (`model_3mf::MAX_UNPACKED`, 2 GB), under the 4 GB its 32 bits allow; a cut file whose header
/// gives more says only that it is incomplete.
const MAX_DECLARED: u64 = crate::model_3mf::MAX_UNPACKED;
/// The pictures of the materials decoded at once (audit 27/11, S.10 a).
const PICTURES_AT_ONCE: usize = 3;

/// Whether `id` is one of the errors of a glTF whose data cannot be read.
pub fn is_error(id: &str) -> bool {
    ERRORS.contains(&id)
}

/// Convert's form of those errors (`is_error`): the file the model names and the model, or only
/// the model in brackets after the sentence.
pub fn convert_error(id: &str, file: &str, name: &str) -> (&'static str, String) {
    let id = ERRORS.into_iter().find(|e| *e == id).unwrap_or(MISSING_BIN);
    (id, if file.is_empty() { format!(" ({name})") } else { format!("{file} ({name})") })
}

/// The error of a data file `uri` that could not be read next to the model: refused because it
/// is out of the model's folder or on the internet, else missing; with its name as the model
/// gives it (percent-decoded, at most 120 characters, without control characters).
pub(crate) fn unread_file(uri: &str) -> String {
    use crate::model::Unread;
    let id = match crate::model::UNREAD.take() {
        Some(Unread::TooLarge(most)) => return crate::model_limit::too_many(crate::model_limit::MEMORY, most),
        Some(Unread::Outside) => OUTSIDE_BIN,
        None if crate::model::leaves_folder(uri) => OUTSIDE_BIN,
        None => MISSING_BIN,
    };
    let name: String = crate::model::percent_decoded(uri).unwrap_or_else(|| uri.to_string()).chars().filter(|c| !c.is_control()).take(120).collect();
    format!("{id}\u{1}{name}")
}

/// The error of a buffer whose data is not there: a file next to the model, data inside the
/// .gltf that cannot be decoded, or a GLB without its block of data.
fn unread_buffer(source: gltf::buffer::Source) -> String {
    match source {
        gltf::buffer::Source::Uri(uri) if uri.starts_with("data:") => format!("{DAMAGED_INSIDE}\u{1}"),
        gltf::buffer::Source::Uri(uri) => unread_file(uri),
        gltf::buffer::Source::Bin => format!("{INCOMPLETE}\u{1}"),
    }
}

/// GLB, and .gltf with its data inside or in the files next to it (`sibling`); compressed ones
/// (Draco, meshopt, quantized) first made plain (`model_gltf_unpack`). A GLB cut short is
/// refused first (`cut`).
pub fn read(bytes: &[u8], sibling: Sibling, unpacked: &crate::model_3mf::Unpacked) -> Result<Mesh, String> {
    if let Some(e) = cut(bytes) {
        return Err(e);
    }
    // A GLB by its first bytes, also when its data is first made plain.
    let limit = if bytes.starts_with(b"glTF") { crate::model_limit::GLB } else { crate::model_limit::GLTF };
    match crate::model_gltf_unpack::plain(bytes, sibling, unpacked)? {
        Some(glb) => read_plain(&glb, sibling, limit),
        None => read_plain(bytes, sibling, limit),
    }
}

/// The error of a GLB cut short, as after a download or a copy that stopped (#178): its header
/// (12 bytes), its JSON or its block of data ends after the file, or the header gives a length
/// larger than the file (which the glTF reader refuses). With the two lengths when the header's
/// is believable: larger than the file and at most `MAX_DECLARED`. A header that gives less than
/// its own 12 bytes is not believed either (the glTF reader would subtract them from it). A whole
/// GLB is left to the reader, whatever its header gives.
fn cut(bytes: &[u8]) -> Option<String> {
    let len = bytes.len() as u64;
    if len < 12 {
        // The first bytes of a GLB's header, or nothing at all.
        return (bytes.starts_with(b"glTF") || b"glTF".starts_with(bytes)).then(|| format!("{CUT}\u{1}"));
    }
    if !bytes.starts_with(b"glTF") {
        return None;
    }
    let u32_at = |at: u64| Some(u64::from(u32::from_le_bytes(bytes.get(at as usize..at as usize + 4)?.try_into().ok()?)));
    let declared = u32_at(8)?;
    // The JSON chunk (8 bytes of header, then the JSON), then the block of data if there is one.
    let parts_cut = match u32_at(12).map(|n| 20 + n) {
        Some(end) if end <= len => len > end && u32_at(end).is_none_or(|n| end + 8 + n > len),
        _ => true,
    };
    if !parts_cut && (12..=len).contains(&declared) {
        return None;
    }
    Some(if declared > len && declared <= MAX_DECLARED { format!("{CUT_SIZES}\u{1}{declared} {len}") } else { format!("{CUT}\u{1}") })
}

/// The sentence of a GLB cut short with its two lengths (`CUT_SIZES`, its detail `declared
/// actual` and then Convert's name), the sizes as the program writes them (`human::size`); the
/// sentence without them when the two read the same ("3.1 MB").
pub(crate) fn cut_text(i18n: &crate::i18n::I18n, id: &str, detail: &str) -> Option<String> {
    if id != CUT_SIZES {
        return None;
    }
    let (declared, rest) = detail.split_once(' ')?;
    let (actual, rest) = rest.split_at(rest.find(' ').unwrap_or(rest.len()));
    let [expected, actual] = [declared, actual].map(|n| n.parse().ok().map(|n| crate::human::size(i18n, n)));
    let (expected, actual) = (expected?, actual?);
    Some(if expected == actual { i18n.t_args(CUT, &[("detail", rest)]) } else { i18n.t_args(CUT_SIZES, &[("expected", &expected), ("actual", &actual), ("detail", rest)]) })
}

fn read_plain(bytes: &[u8], sibling: Sibling, limit: crate::model_limit::Limit) -> Result<Mesh, String> {
    let g = gltf::Gltf::from_slice(bytes).map_err(|e| gltf_error(e.to_string()))?;
    counts_fit(&g.document, limit)?;
    if !g.document.meshes().all(|m| m.primitives().all(|p| readable(&p))) {
        return Err("an accessor of a kind the reading does not take".into());
    }
    let inside = buffers(&g, sibling)?;
    let data = |b: gltf::Buffer<'_>| match b.source() {
        gltf::buffer::Source::Bin => g.blob.as_deref(),
        gltf::buffer::Source::Uri(_) => inside[b.index()].as_deref(),
    };
    reading_fits(&g.document, limit, bytes.len() + inside.iter().flatten().map(Vec::len).sum::<usize>())?;
    let mut b = Builder::up_to(limit);
    let mut extra: Extra = (Vec::new(), Vec::new(), HashMap::new(), HashSet::new(), 0);
    // The materials' pictures, read once: in the file, in base64, or next to it; decoded in
    // parallel (a 2048² picture takes ~30 ms).
    let (mut wanted, mut met): (Vec<gltf::Image>, HashSet<usize>) = Default::default();
    for mat in g.document.materials() {
        let pbr = mat.pbr_metallic_roughness();
        let textures = [base(&mat).0.map(|t| t.texture()), pbr.metallic_roughness_texture().map(|t| t.texture()), mat.normal_texture().map(|t| t.texture()), mat.occlusion_texture().map(|t| t.texture()), mat.emissive_texture().map(|t| t.texture())];
        for img in textures.into_iter().flatten().map(|t| t.source()) {
            if met.insert(img.index()) {
                wanted.push(img);
            }
        }
    }
    let read = |img: &gltf::Image| match img.source() {
        gltf::image::Source::View { view, .. } => data(view.buffer()).and_then(|d| d.get(view.offset()..view.offset() + view.length())).map(<[u8]>::to_vec),
        gltf::image::Source::Uri { uri, .. } if uri.starts_with("data:") => uri.split_once(";base64,").and_then(|(_, d)| base64::engine::general_purpose::STANDARD.decode(d).ok()),
        gltf::image::Source::Uri { uri, .. } => sibling(uri),
    };
    // A few at a time (one may take 512 MB decoded), and none read beyond the pictures the model
    // keeps (`model::MAX_TEXTURES`): those are left out, as `Builder::texture` says (audit 27/11,
    // S.10 a: all of them were decoded at once, one a core).
    use rayon::prelude::*;
    let mut left = wanted.as_slice();
    while !left.is_empty() {
        let room = b.pictures_room();
        if room == 0 {
            b.texture(image::RgbaImage::new(1, 1));
            break;
        }
        let (now, rest) = left.split_at(left.len().min(room).min(PICTURES_AT_ONCE));
        let bytes: Vec<Option<Vec<u8>>> = now.iter().map(read).collect();
        let rgba = |(img, cut): crate::model::Picture| (img.into_rgba8().into(), cut);
        let decoded: Vec<Option<crate::model::Picture>> = bytes.into_par_iter().map(|d| d.and_then(|d| crate::model::picture(&d)).map(rgba)).collect();
        for (img, pic) in now.iter().zip(decoded) {
            let k = pic.map_or(0, |p| b.keep(p));
            extra.2.insert(img.index(), k);
        }
        left = rest;
    }
    match g.document.default_scene().or_else(|| g.document.scenes().next()) {
        Some(scene) => {
            for node in scene.nodes() {
                gltf_node(&mut b, &mut extra, &node, &IDENTITY, &data, 0)?;
            }
        }
        None => {
            for mesh in g.document.meshes() {
                gltf_mesh(&mut b, &mut extra, &mesh, &IDENTITY, &data)?;
            }
        }
    }
    if extra.4 > 0 {
        log!("glTF: nodes already placed and met again, left out: {}", extra.4);
    }
    crate::model_lines::add(&mut b, &extra.0, &extra.1)?;
    b.finish(false)
}

/// The data of each buffer, written in the file or in one next to it; `None` for that of a GLB.
fn buffers(g: &gltf::Gltf, sibling: Sibling) -> Result<Vec<Option<Vec<u8>>>, String> {
    g.document
        .buffers()
        .map(|b| {
            let read = match b.source() {
                gltf::buffer::Source::Uri(uri) if uri.starts_with("data:") => uri.split_once(";base64,").and_then(|(_, data)| base64::engine::general_purpose::STANDARD.decode(data).ok()),
                gltf::buffer::Source::Uri(uri) => sibling(uri),
                gltf::buffer::Source::Bin => return if g.blob.is_some() { Ok(None) } else { Err(unread_buffer(b.source())) },
            };
            // Said at once: why a file was not read is known until the next one is.
            read.map(Some).ok_or_else(|| unread_buffer(b.source()))
        })
        .collect()
}

/// Counted from the accessors before the data is read (T5, Piero 22/11/2026): the triangles,
/// the lines and points, and every accessor a primitive reads (audit 27/11, D.1).
fn counts_fit(doc: &gltf::Document, limit: crate::model_limit::Limit) -> Result<(), String> {
    limit.check(triangles(doc))?;
    crate::model_lines::fits(lines_and_points(doc), limit)?;
    accessors_fit(doc, limit)
}

/// The triangles the reading makes (`gltf_node`, `gltf_mesh`), from the accessors' counts alone:
/// every node of the scene once, each mesh at every node that places it, primitives without
/// points left out as the reading leaves them. Triangles the reading drops (indices that point
/// nowhere) still count: never fewer than the reading's.
fn triangles(doc: &gltf::Document) -> usize {
    use gltf::mesh::Mode;
    counted(doc, |p, n| match p.mode() {
        Mode::Triangles => n / 3,
        Mode::TriangleStrip | Mode::TriangleFan => n.saturating_sub(2),
        _ => 0,
    })
}

/// The segments and points the reading gathers (`gltf_mesh`, made solid by `model_lines`), counted
/// the same way, before the data is read (audit 27/11, D.1): never fewer than the reading's.
fn lines_and_points(doc: &gltf::Document) -> usize {
    use gltf::mesh::Mode;
    counted(doc, |p, n| match p.mode() {
        Mode::Points | Mode::LineLoop => n,
        Mode::Lines => n / 2,
        Mode::LineStrip => n.saturating_sub(1),
        _ => 0,
    })
}

/// `count` of each primitive with points (and the number of its corners: its indices, else its
/// points) added up as the reading meets them: every node of the scene once, each mesh at every
/// node that places it, without a scene every mesh once.
fn counted(doc: &gltf::Document, count: impl Fn(&gltf::Primitive, usize) -> usize) -> usize {
    let mesh = |m: &gltf::Mesh| {
        m.primitives()
            .filter_map(|p| {
                let pos = p.get(&gltf::Semantic::Positions)?;
                Some(count(&p, p.indices().map_or(pos.count(), |i| i.count())))
            })
            .fold(0, usize::saturating_add)
    };
    fn node(n: &gltf::Node, seen: &mut HashSet<usize>, depth: u32, mesh: &dyn Fn(&gltf::Mesh) -> usize) -> usize {
        // As `gltf_node`: too deep is refused by the reading, a node met again placed once.
        if depth > 64 || !seen.insert(n.index()) {
            return 0;
        }
        n.children().map(|c| node(&c, seen, depth + 1, mesh)).fold(n.mesh().map_or(0, |m| mesh(&m)), usize::saturating_add)
    }
    let mut seen = HashSet::new();
    match doc.default_scene().or_else(|| doc.scenes().next()) {
        Some(scene) => scene.nodes().map(|n| node(&n, &mut seen, 0, &mesh)).fold(0, usize::saturating_add),
        None => doc.meshes().map(|m| mesh(&m)).fold(0, usize::saturating_add),
    }
}

/// Every accessor a primitive reads (its points, normals, colours, coordinates, indices) within
/// what a model may bring (`Limit::offered`), before it is read: an accessor "sparse" without
/// data behind it gives as many zeros as its `count` says, and the reading would reserve them
/// all at once (a .gltf of 1 KB asked for tens of GB; audit 27/11, D.1 = S.3).
fn accessors_fit(doc: &gltf::Document, limit: crate::model_limit::Limit) -> Result<(), String> {
    let most = limit.offered();
    let too_many = doc.meshes().flat_map(|m| m.primitives().collect::<Vec<_>>()).any(|p| p.attributes().map(|(_, a)| a).chain(p.indices()).any(|a| a.count() > most));
    if too_many { Err(crate::model_limit::too_many(crate::model_limit::OFFERED, most)) } else { Ok(()) }
}

/// Whether the library can read what `gltf_mesh` asks it of a primitive: it stops the reading (a
/// panic) at numbers of a kind it does not take there, and at a view whose steps are shorter than
/// what is read at each (audit 30/12, C30b.8).
fn readable(p: &gltf::Primitive) -> bool {
    use gltf::accessor::{DataType as T, Dimensions as D};
    let whole = |a: &gltf::Accessor, size: usize| {
        let long = |v: gltf::buffer::View, size: usize| v.stride().is_none_or(|s| s >= size);
        let sparse = a.sparse().is_none_or(|s| {
            long(s.indices().view(), s.indices().index_type().size()) && long(s.values().view(), size)
        });
        sparse && a.view().is_none_or(|v| long(v, size))
    };
    let set = coords_set(p);
    let attribute = |(kind, a): (gltf::Semantic, gltf::Accessor)| match kind {
        gltf::Semantic::Positions | gltf::Semantic::Normals => whole(&a, 12),
        gltf::Semantic::Colors(0) => matches!(a.data_type(), T::U8 | T::U16 | T::F32) && matches!(a.dimensions(), D::Vec3 | D::Vec4) && whole(&a, a.size()),
        gltf::Semantic::TexCoords(s) if s == set => matches!(a.data_type(), T::U8 | T::U16 | T::F32) && whole(&a, 2 * a.data_type().size()),
        _ => true,
    };
    let index = |a: gltf::Accessor| matches!(a.data_type(), T::U8 | T::U16 | T::U32) && whole(&a, a.data_type().size());
    p.attributes().all(attribute) && p.indices().is_none_or(index)
}

/// The most bytes the reading of one primitive may collect, a point (`Limit::offered`) with its
/// normal, colour and coordinates: 44 bytes (`collected`). What `Builder` takes of a primitive
/// stays within it (its points and triangles together within `offered`, a triangle's three
/// indices 36 bytes); a model at the cap of its format with three points of its own for each
/// triangle and every attribute collects 56 bytes a point, 3.4 GB for a GLB of 20 million
/// triangles, within the 3.5 GB of this, and its peak within the 8 GB of the caps (D1).
const BYTES_A_POINT: usize = 44;

/// The bytes the reading of one primitive collects (`gltf_mesh`), each accessor at its own
/// count: a point, a normal and a colour 12 bytes, coordinates 8 (the set of the base colour's
/// picture, `coords_set`), an index 4 with the triangles it makes (`tris` and its copy for
/// `Builder`): 8 more for triangles, 24 for strips, fans, lines and points; without indices, the
/// points' own. Apart, of these bytes, the zeros of the accessors "sparse" without a bufferView,
/// which the file does not hold.
fn collected(prim: &gltf::Primitive) -> (usize, usize) {
    use gltf::mesh::Mode;
    let (mut all, mut zeros) = (0usize, 0usize);
    let mut charge = |a: Option<gltf::Accessor>, each: usize| {
        let Some(a) = a else { return };
        let bytes = a.count().saturating_mul(each);
        all = all.saturating_add(bytes);
        if a.view().is_none() {
            zeros = zeros.saturating_add(bytes);
        }
    };
    let index = if prim.mode() == Mode::Triangles { 12 } else { 28 };
    let indices = prim.indices();
    charge(prim.get(&gltf::Semantic::Positions), 12 + if indices.is_none() { index } else { 0 });
    charge(indices, index);
    if matches!(prim.mode(), Mode::Triangles | Mode::TriangleStrip | Mode::TriangleFan) {
        charge(prim.get(&gltf::Semantic::Normals), 12);
        charge(prim.get(&gltf::Semantic::Colors(0)), 12);
        charge(prim.get(&gltf::Semantic::TexCoords(coords_set(prim))), 8);
    }
    (all, zeros)
}

/// The memory the reading will ask for, all the accessors of a primitive together, before any
/// is read (audit 27/11, D.1, what was left: four "sparse" attributes, each within what a model
/// may bring, collected 3.5 GB from a .gltf of 1 KB): each primitive within `BYTES_A_POINT` for
/// each point a model may bring, its vectors freed before the next; and the zeros without data
/// behind them, at every placement as `Builder` keeps the points of each (`counted`), within what
/// the `held` bytes of the file and its buffers may unpack to (`model_3mf::may_unpack`), as they
/// are made from nothing the file holds. Refused with `MEMORY`.
fn reading_fits(doc: &gltf::Document, limit: crate::model_limit::Limit, held: usize) -> Result<(), String> {
    let most = limit.offered().saturating_mul(BYTES_A_POINT);
    if let Some(all) = doc.meshes().flat_map(|m| m.primitives().collect::<Vec<_>>()).map(|p| collected(&p).0).find(|&all| all > most) {
        return Err(crate::model_limit::too_many(crate::model_limit::MEMORY, all));
    }
    let zeros = counted(doc, |p, _| collected(p).1);
    if zeros as u64 > crate::model_3mf::may_unpack(held as u64) {
        return Err(crate::model_limit::too_many(crate::model_limit::MEMORY, zeros));
    }
    Ok(())
}

/// Line segments and points of a glTF, made solid at the end (`model_lines`), the number of
/// each image's picture in the model (`Builder::texture`, 0 when it could not be read), the
/// nodes already placed, and how many times one of them was met again.
type Extra = (Vec<crate::model_lines::Segment>, Vec<crate::model_lines::Point>, HashMap<usize, u16>, HashSet<usize>, usize);

/// Fluent id of the warning for a node met again in the hierarchy (#179).
pub const NODE_AGAIN: &str = "model-node-again";
/// The same said of a file made from the model (Save as…, Export as a 3D model…): it has that part once.
pub const NODE_AGAIN_SAVED: &str = "model-node-again-saved";

fn gltf_node<'a, 's, F: Clone + for<'x> Fn(gltf::Buffer<'x>) -> Option<&'s [u8]>>(b: &mut Builder, extra: &mut Extra, node: &gltf::Node<'a>, parent: &Mat4, data: &F, depth: u32) -> Result<(), String> {
    if depth > 64 {
        return Err("nodes nested too deep".into());
    }
    // The nodes are trees, each node with one parent at most (glTF 2.0, "Nodes and Hierarchy"):
    // a node met again (two parents, listed twice, a loop) is placed once, so that a file cannot
    // place its nodes over and over; said in the log (the first ten) and in the viewer (#179).
    if !extra.3.insert(node.index()) {
        if extra.4 < 10 {
            log!("glTF: node {} met again in the hierarchy (glTF allows one parent): placed once", node.index());
        }
        extra.4 += 1;
        b.warn(NODE_AGAIN);
        return Ok(());
    }
    let m = mul(parent, &node.transform().matrix());
    if let Some(mesh) = node.mesh() {
        gltf_mesh(b, extra, &mesh, &m, data)?;
        crate::model_lines::fits(extra.0.len() + extra.1.len(), b.limit())?;
    }
    for child in node.children() {
        gltf_node(b, extra, &child, &m, data, depth + 1)?;
    }
    Ok(())
}

fn gltf_mesh<'a, 's, F: Clone + for<'x> Fn(gltf::Buffer<'x>) -> Option<&'s [u8]>>(b: &mut Builder, extra: &mut Extra, mesh: &gltf::Mesh<'a>, m: &Mat4, data: &F) -> Result<(), String> {
    use gltf::mesh::Mode;
    for prim in mesh.primitives() {
        let r = prim.reader(data.clone());
        let Some(pos) = r.read_positions() else { continue };
        let pos: Vec<[f32; 3]> = pos.map(|p| apply(m, p)).collect();
        if !matches!(prim.mode(), Mode::Triangles | Mode::TriangleStrip | Mode::TriangleFan) {
            let idx: Vec<u32> = r.read_indices().map_or_else(|| (0..pos.len() as u32).collect(), |i| i.into_u32().collect());
            let at = |i: u32| pos.get(i as usize).copied();
            let pairs: Vec<[u32; 2]> = match prim.mode() {
                Mode::Lines => idx.as_chunks::<2>().0.to_vec(),
                Mode::LineStrip => idx.windows(2).map(|w| [w[0], w[1]]).collect(),
                Mode::LineLoop => idx.windows(2).map(|w| [w[0], w[1]]).chain(idx.first().zip(idx.last()).map(|(&a, &z)| [z, a])).collect(),
                Mode::Points => {
                    extra.1.extend(idx.iter().filter_map(|&i| Some((at(i)?, None))));
                    continue;
                }
                _ => continue,
            };
            extra.0.extend(pairs.iter().filter_map(|&[a, z]| Some((at(a)?, at(z)?, None))));
            continue;
        }
        let idx: Vec<u32> = match r.read_indices() {
            Some(i) => i.into_u32().collect(),
            None => (0..pos.len() as u32).collect(),
        };
        let tris: Vec<[u32; 3]> = match prim.mode() {
            Mode::TriangleStrip => crate::model::polygon::strip(idx.len()).map(|t| t.map(|i| idx[i])).collect(),
            Mode::TriangleFan => crate::model::polygon::fan(idx.len()).map(|t| t.map(|i| idx[i])).collect(),
            _ => idx.as_chunks::<3>().0.to_vec(),
        };
        let vc: Vec<[f32; 3]> = r.read_colors(0).map(|c| c.into_rgb_f32().collect()).unwrap_or_default();
        let base = base(&prim.material()).1;
        let base = [base[0], base[1], base[2]];
        // glTF colours are linear: brought to sRGB for the screen.
        let srgb = |c: [f32; 3]| c.map(|v| (v.clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0) as u8);
        let colors = |i: usize| {
            let c = average(&vc, tris[i]).unwrap_or([1.0; 3]);
            (base != [1.0; 3] || !vc.is_empty()).then(|| srgb([c[0] * base[0], c[1] * base[1], c[2] * base[2]]))
        };
        let (tex, uvs, set) = texture_coords(&prim, &r, &extra.2);
        let surface = if prim.material().unlit() { 0 } else { b.surface(surface(&prim.material(), &extra.2, set)) };
        // Normals turned with the node (scaled unevenly they lean a little: kept simple).
        let origin = apply(m, [0.0; 3]);
        let normals: Vec<[f32; 3]> = r.read_normals().map(|n| n.map(|v| std::array::from_fn(|k| apply(m, v)[k] - origin[k])).collect()).unwrap_or_default();
        let shine = |i: usize| {
            let corners = tris[i].map(|v| uvs.get(v as usize).copied());
            let uv = corners.iter().all(Option::is_some).then(|| (corners.map(|c| c.unwrap_or_default()), tex));
            let n = tris[i].map(|v| normals.get(v as usize).copied());
            (uv, surface, n.iter().all(Option::is_some).then(|| n.map(Option::unwrap_or_default)))
        };
        b.add_shiny(pos, tris.clone(), colors, shine)?;
    }
    Ok(())
}

/// The base colour's picture and factor: metallic-roughness's, or the diffuse of a
/// specular-glossiness material (KHR_materials_pbrSpecularGlossiness, written by older
/// exporters; audit 6.16), which takes its place as Blender reads it.
fn base<'a>(mat: &gltf::Material<'a>) -> (Option<gltf::texture::Info<'a>>, [f32; 4]) {
    match mat.pbr_specular_glossiness() {
        Some(sg) => (sg.diffuse_texture(), sg.diffuse_factor()),
        None => {
            let pbr = mat.pbr_metallic_roughness();
            (pbr.base_color_texture(), pbr.base_color_factor())
        }
    }
}

/// The material's surface: factors, and the pictures (`Builder::texture`) read on the base
/// colour's texture coordinates `set`; one on another set is left out (an occlusion baked on a
/// second set would darken the wrong places), and so is a glow whose picture is missing.
// ponytail: each picture's own texture transform is not followed
fn surface(mat: &gltf::Material, tex: &HashMap<usize, u16>, set: u32) -> Surface {
    let pic = |t: Option<(gltf::Texture, u32)>| t.filter(|(_, s)| *s == set).and_then(|(t, _)| tex.get(&t.source().index()).copied()).unwrap_or(0);
    let pbr = mat.pbr_metallic_roughness();
    let occlusion = mat.occlusion_texture().map(|t| (t.texture(), t.tex_coord()));
    let glow_map = pic(mat.emissive_texture().map(|t| (t.texture(), t.tex_coord())));
    let lost = mat.emissive_texture().is_some() && glow_map == 0;
    let glow = mat.emissive_factor().map(|v| if lost { 0.0 } else { (v * mat.emissive_strength().unwrap_or(1.0)).clamp(0.0, 1.0).powf(1.0 / 2.2) });
    let occlusion_map = pic(occlusion.clone());
    // Specular-glossiness: not metal, as rough as it is not glossy.
    let gloss = mat.pbr_specular_glossiness().map(|sg| sg.glossiness_factor());
    Surface {
        metallic: if gloss.is_some() { 0.0 } else { pbr.metallic_factor() },
        roughness: gloss.map_or(pbr.roughness_factor(), |g| 1.0 - g),
        occlusion: if occlusion_map > 0 { mat.occlusion_texture().map_or(0.0, |o| o.strength()) } else { 0.0 },
        glow,
        bumps: pic(mat.normal_texture().map(|t| (t.texture(), t.tex_coord()))),
        rough_metal: pic(pbr.metallic_roughness_texture().map(|t| (t.texture(), t.tex_coord()))),
        occlusion_map,
        glow_map,
    }
}

/// The picture of a primitive's base colour (0 without one) and the texture coordinates, of its
/// set (else the first), moved, turned and scaled as KHR_texture_transform says; and that set.
fn texture_coords<'a, 's, F: Clone + for<'x> Fn(gltf::Buffer<'x>) -> Option<&'s [u8]>>(prim: &gltf::Primitive<'a>, r: &gltf::mesh::Reader<'a, 's, F>, tex: &HashMap<usize, u16>) -> (u16, Vec<[f32; 2]>, u32) {
    let info = base(&prim.material()).0;
    let k = info.as_ref().and_then(|i| tex.get(&i.texture().source().index()).copied()).unwrap_or(0);
    let transform = info.as_ref().and_then(|i| i.texture_transform());
    let set = coords_set(prim);
    let Some(coords) = r.read_tex_coords(set) else { return (0, Vec::new(), set) };
    let fix = |uv: [f32; 2]| match &transform {
        Some(t) => {
            let ([sx, sy], [ox, oy], (sin, cos)) = (t.scale(), t.offset(), t.rotation().sin_cos());
            let (x, y) = (uv[0] * sx, uv[1] * sy);
            [cos * x + sin * y + ox, -sin * x + cos * y + oy]
        }
        None => uv,
    };
    (k, coords.into_f32().map(fix).collect(), set)
}

/// The set of texture coordinates the base colour's picture is read on (`texture_coords`): its
/// texture's, or its transform's (KHR_texture_transform).
fn coords_set(prim: &gltf::Primitive) -> u32 {
    let info = base(&prim.material()).0;
    info.as_ref().and_then(|i| i.texture_transform()).and_then(|t| t.tex_coord()).or(info.as_ref().map(|i| i.tex_coord())).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use base64::Engine;

    /// A glTF with one triangle in node 2, its data inside, child of nodes 0 and 1; `scene`: the
    /// scene's nodes.
    fn triangle(scene: &str) -> String {
        let floats: Vec<u8> = [0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0].iter().flat_map(|f| f.to_le_bytes()).collect();
        let data = base64::engine::general_purpose::STANDARD.encode(floats);
        format!(
            r#"{{"asset":{{"version":"2.0"}},"buffers":[{{"uri":"data:application/octet-stream;base64,{data}","byteLength":36}}],"bufferViews":[{{"buffer":0,"byteLength":36}}],"accessors":[{{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","max":[1,1,0],"min":[0,0,0]}}],"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}}}}]}}],"nodes":[{{"children":[2]}},{{"children":[2]}},{{"mesh":0}}],"scenes":[{{"nodes":[{scene}]}}],"scene":0}}"#
        )
    }

    /// #178: a .gltf whose .bin is not next to it is refused naming that file, plain or packed
    /// (which said "no triangles in the file"), in the user's language.
    #[test]
    fn missing_bin_named() {
        let body = r#""buffers":[{"uri":"missing%20model.bin","byteLength":36}],"bufferViews":[{"buffer":0,"byteLength":36}],"accessors":[{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","max":[1,1,0],"min":[0,0,0]}],"meshes":[{"primitives":[{"attributes":{"POSITION":0}}]}],"nodes":[{"mesh":0}],"scenes":[{"nodes":[0]}],"scene":0"#;
        for packed in ["", r#""extensionsUsed":["KHR_mesh_quantization"],"#] {
            let gltf = format!(r#"{{"asset":{{"version":"2.0"}},{packed}{body}}}"#);
            let e = crate::model::parse(gltf.as_bytes(), "a.gltf").unwrap_err();
            assert_eq!(e, format!("{}\u{1}missing model.bin", super::MISSING_BIN), "{packed}");
            assert_eq!(crate::i18n::I18n::new("en").load_error(&e), "The file with the model's data is missing: missing model.bin");
            assert_eq!(crate::i18n::I18n::new("it").load_error(&e), "Manca il file con i dati del modello: missing model.bin");
            // Convert: the file, and the model it belongs to.
            let job = crate::batch::Job { format: Some(crate::encode::Format::Png), ..Default::default() };
            let (id, detail) = crate::batch::convert(gltf.as_bytes(), "a.gltf", &job).unwrap_err();
            assert_eq!(crate::i18n::I18n::new("en").error(id, &detail), "The file with the model's data is missing: missing model.bin (a.gltf)");
        }
        // A control character in the name does not reach the message (`\u{1}` separates the id).
        assert_eq!(super::unread_file("a%01b.bin"), format!("{}\u{1}ab.bin", super::MISSING_BIN));
    }

    /// A glTF with one triangle whose data is in `buffer` (the buffer's JSON object), plain or
    /// packed (`KHR_mesh_quantization`, read through `model_gltf_unpack`).
    fn with_buffer(buffer: &str, packed: bool) -> String {
        let packed = if packed { r#""extensionsUsed":["KHR_mesh_quantization"],"# } else { "" };
        format!(
            r#"{{"asset":{{"version":"2.0"}},{packed}"buffers":[{buffer}],"bufferViews":[{{"buffer":0,"byteLength":36}}],"accessors":[{{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","max":[1,1,0],"min":[0,0,0]}}],"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}}}}]}}],"nodes":[{{"mesh":0}}],"scenes":[{{"nodes":[0]}}],"scene":0}}"#
        )
    }

    /// The text of `e` in English and Italian.
    fn said(e: &str) -> [String; 2] {
        ["en", "it"].map(|lang| crate::i18n::I18n::new(lang).load_error(e))
    }

    /// Convert's text (English) of the glTF `bytes` named `name`.
    fn converted(bytes: &[u8], name: &str) -> String {
        let job = crate::batch::Job { format: Some(crate::encode::Format::Png), ..Default::default() };
        let (id, detail) = crate::batch::convert(bytes, name, &job).unwrap_err();
        crate::i18n::I18n::new("en").error(id, &detail)
    }

    /// #178: data written inside the .gltf (base64) that cannot be decoded is said to be damaged,
    /// not a missing file, plain or packed, in the user's language and in Convert.
    #[test]
    fn damaged_data_inside() {
        for packed in [false, true] {
            let gltf = with_buffer(r#"{"uri":"data:application/octet-stream;base64,@@@@","byteLength":36}"#, packed);
            let e = crate::model::parse(gltf.as_bytes(), "a.gltf").unwrap_err();
            assert_eq!(e, format!("{}\u{1}", super::DAMAGED_INSIDE), "packed {packed}");
            let [en, it] = said(&e);
            assert_eq!(en, "The model's data written inside the file is damaged");
            assert_eq!(it, "I dati del modello scritti dentro il file sono rovinati");
            assert_eq!(converted(gltf.as_bytes(), "a.gltf"), "The model's data written inside the file is damaged (a.gltf)");
        }
    }

    /// #178: a GLB without its block of data (chunk BIN) is said to be incomplete, plain or packed.
    #[test]
    fn glb_without_its_data() {
        for packed in [false, true] {
            let mut json = with_buffer(r#"{"byteLength":36}"#, packed).into_bytes();
            while !json.len().is_multiple_of(4) {
                json.push(b' ');
            }
            let mut glb = b"glTF".to_vec();
            glb.extend(2u32.to_le_bytes());
            glb.extend((20 + json.len() as u32).to_le_bytes());
            glb.extend((json.len() as u32).to_le_bytes());
            glb.extend(b"JSON");
            glb.extend(&json);
            let e = crate::model::parse(&glb, "a.glb").unwrap_err();
            assert_eq!(e, format!("{}\u{1}", super::INCOMPLETE), "packed {packed}");
            let [en, it] = said(&e);
            assert_eq!(en, "The file is incomplete: the block with the model's data is missing");
            assert_eq!(it, "Il file è incompleto: manca il blocco con i dati del modello");
            assert_eq!(converted(&glb, "a.glb"), "The file is incomplete: the block with the model's data is missing (a.glb)");
        }
    }

    /// A GLB with one triangle, its block of data whole; `packed` as in `with_buffer`.
    fn whole_glb(packed: bool) -> Vec<u8> {
        let mut json = with_buffer(r#"{"byteLength":36}"#, packed).into_bytes();
        while !json.len().is_multiple_of(4) {
            json.push(b' ');
        }
        let floats: Vec<u8> = [0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0].iter().flat_map(|f| f.to_le_bytes()).collect();
        let mut glb = b"glTF".to_vec();
        glb.extend(2u32.to_le_bytes());
        glb.extend((28 + json.len() as u32 + 36).to_le_bytes());
        glb.extend((json.len() as u32).to_le_bytes());
        glb.extend(b"JSON");
        glb.extend(&json);
        glb.extend(36u32.to_le_bytes());
        glb.extend(b"BIN\0");
        glb.extend(floats);
        glb
    }

    /// The error of `bytes` read as a GLB, and its text in English and Italian.
    fn refused(bytes: &[u8]) -> (String, [String; 2]) {
        let e = crate::model::parse(bytes, "a.glb").unwrap_err();
        let said = said(&e);
        (e, said)
    }

    const CUT_EN: &str = "The file is incomplete";
    const CUT_IT: &str = "Il file è incompleto";

    /// #178: a GLB cut short (a download that stopped), in its block of data or in its JSON, plain
    /// or packed: when its header gives the whole length, the two sizes are said; when it gives the
    /// cut one, only that it is incomplete. The library said "could not completely read the object"
    /// (data) or "chunk length (…) exceeds data length" (JSON).
    #[test]
    fn glb_cut() {
        for packed in [false, true] {
            let glb = whole_glb(packed);
            assert_eq!(crate::model::parse(&glb, "a.glb").unwrap().tris.len(), 1, "packed {packed}");
            let json_end = glb.len() - 36 - 8;
            // In the middle of the data, of the block's header, of the JSON, of the JSON's header.
            for cut in [glb.len() - 18, json_end + 4, json_end, json_end - 10, 16] {
                let short = &glb[..cut];
                let (e, _) = refused(short);
                assert_eq!(e, format!("{}\u{1}{} {cut}", super::CUT_SIZES, glb.len()), "packed {packed} cut {cut}");
                // Sizes of less than a KB, in bytes.
                let sizes = format!("it should be {}\u{a0}bytes but it is {cut}\u{a0}bytes", glb.len());
                assert!(said(&e)[0].starts_with(&format!("{CUT_EN}: {sizes}")), "packed {packed} cut {cut}");
                assert!(converted(short, "a.glb").starts_with(&format!("The file is incomplete (a.glb): {sizes}")), "packed {packed} cut {cut}");
                // The header gives the cut length: nothing to compare. Cut right after its JSON,
                // it is a whole GLB without its block of data.
                let mut lying = short.to_vec();
                lying[8..12].copy_from_slice(&(cut as u32).to_le_bytes());
                let id = if cut == json_end { super::INCOMPLETE } else { super::CUT };
                assert_eq!(refused(&lying).0, format!("{id}\u{1}"), "packed {packed} cut {cut}");
                if id == super::CUT {
                    assert_eq!(refused(&lying).1, [CUT_EN, CUT_IT], "packed {packed} cut {cut}");
                }
            }
            // Every length short of the whole: never a sentence of the library.
            for cut in 0..glb.len() {
                let e = crate::model::parse(&glb[..cut], "a.glb").unwrap_err();
                assert!(e.starts_with("error-glb-cut"), "packed {packed} cut {cut}: {e}");
            }
        }
    }

    /// #178: the two sizes in the user's language, in the viewer and in Convert (also in the
    /// summary's Markdown): a GLB of 12.4 MB cut at 3.1 MB.
    #[test]
    fn glb_cut_sizes() {
        let (declared, actual) = (13_002_342_u32, 3_250_586_usize);
        let mut glb = whole_glb(false);
        let json_end = glb.len() - 36 - 8;
        glb[8..12].copy_from_slice(&declared.to_le_bytes());
        glb[json_end..json_end + 4].copy_from_slice(&(declared - json_end as u32 - 8).to_le_bytes());
        glb.resize(actual, 0);
        let (e, [en, it]) = refused(&glb);
        assert_eq!(e, format!("{}\u{1}{declared} {actual}", super::CUT_SIZES));
        // Save as… and Export as a 3D model… read it the same way, and say it with `load_error`.
        let none: crate::model::Sibling = &|_| None;
        assert_eq!(crate::decode::decode_full_noted(&glb, "a.glb", none).unwrap_err(), e);
        assert_eq!(crate::model_export::export_file(&glb, "a.glb", none, crate::model_export::Kind::Stl, &|_| true, &crate::model_export::Beside { stem: "b", free: &|n| n.to_string() }).unwrap_err(), e);
        assert_eq!(en, "The file is incomplete: it should be 12.4\u{a0}MB but it is 3.1\u{a0}MB.\nPerhaps the download or the copy stopped: try downloading or copying it again.");
        assert_eq!(it, "Il file è incompleto: dovrebbe essere di 12,4\u{a0}MB ma è di 3,1\u{a0}MB.\nForse lo scaricamento o la copia si è interrotta: prova a scaricarlo o copiarlo di nuovo.");
        assert_eq!(converted(&glb, "a b.glb"), "The file is incomplete (a b.glb): it should be 12.4\u{a0}MB but it is 3.1\u{a0}MB.\nPerhaps the download or the copy stopped: try downloading or copying it again.");
        let job = crate::batch::Job { format: Some(crate::encode::Format::Png), ..Default::default() };
        let (id, detail) = crate::batch::convert(&glb, "a.glb", &job).unwrap_err();
        let sizes = crate::save_dialogs::md("it should be 12.4\u{a0}MB but it is 3.1\u{a0}MB");
        assert!(crate::i18n::I18n::new("en").error_md(id, &detail).contains(&sizes));
    }

    /// #178: a header cut itself (less than 12 bytes), or one that gives a length that cannot be
    /// right (less than its own 12 bytes, or more than `MAX_DECLARED`), says only that the file is
    /// incomplete; a GLB whose parts are whole opens whatever its header gives, if it is believable.
    #[test]
    fn glb_cut_header() {
        let plain = (format!("{}\u{1}", super::CUT), [CUT_EN.to_string(), CUT_IT.to_string()]);
        for header in [&b""[..], b"g", b"glT", b"glTF", b"glTF\x02\0\0\0\x10\0\0"] {
            assert_eq!(refused(header), plain, "{header:?}");
        }
        for packed in [false, true] {
            let glb = whole_glb(packed);
            for declared in [super::MAX_DECLARED as u32 + 1, u32::MAX] {
                let mut short = glb[..glb.len() - 18].to_vec();
                short[8..12].copy_from_slice(&declared.to_le_bytes());
                assert_eq!(refused(&short), plain, "packed {packed} declared {declared}");
            }
            // Less than the header: the library would subtract the header from it.
            for declared in [0u32, 11] {
                let mut whole = glb.clone();
                whole[8..12].copy_from_slice(&declared.to_le_bytes());
                assert_eq!(refused(&whole), plain, "packed {packed} declared {declared}");
            }
            // Whole parts and a header that gives less than the file (bytes after the model): read.
            let mut longer = glb.clone();
            longer.extend([0; 8]);
            assert_eq!(crate::model::parse(&longer, "a.glb").unwrap().tris.len(), 1, "packed {packed}");
        }
    }

    /// #178: a .gltf whose data file is in a folder above, at a whole path or on the internet is
    /// not said missing: EyeCanSee does not read there (`model::sibling_path` refuses it).
    #[test]
    fn data_file_outside_the_folder() {
        for (uri, name) in [("../x.bin", "../x.bin"), ("%2E%2E/x.bin", "../x.bin"), ("/x.bin", "/x.bin"), ("C:/x.bin", "C:/x.bin"), (r"C:\\x.bin", r"C:\x.bin"), ("http://h/x.bin", "http://h/x.bin"), ("https://h/x.bin", "https://h/x.bin")] {
            for packed in [false, true] {
                let gltf = with_buffer(&format!(r#"{{"uri":"{uri}","byteLength":36}}"#), packed);
                let e = crate::model::parse(gltf.as_bytes(), "a.gltf").unwrap_err();
                assert_eq!(e, format!("{}\u{1}{name}", super::OUTSIDE_BIN), "{uri} packed {packed}");
            }
        }
        let e = super::unread_file("https://h/x.bin");
        let [en, it] = said(&e);
        assert_eq!(en, "The file with the model's data is not read: EyeCanSee does not read files outside the model's folder or from the internet.\nhttps://h/x.bin");
        assert_eq!(it, "Il file con i dati del modello non viene letto: EyeCanSee non legge file fuori dalla cartella del modello né da internet.\nhttps://h/x.bin");
        let gltf = with_buffer(r#"{"uri":"../x.bin","byteLength":36}"#, false);
        assert_eq!(converted(gltf.as_bytes(), "a.gltf"), "The file with the model's data is not read: EyeCanSee does not read files outside the model's folder or from the internet.\n../x.bin (a.gltf)");
        // A name that is not out of the folder, even one that cannot be decoded, is missing.
        assert_eq!(super::unread_file("%2"), format!("{}\u{1}%2", super::MISSING_BIN));
    }

    /// Audit 30/12, C30b.8: accessors that the library cannot read as they are written stopped it,
    /// and the error was its own words: the points in a view whose steps are shorter than a point, the
    /// indices as numbers with a comma, a colour of two values. Said as a damaged file.
    #[test]
    fn accessors_the_library_cannot_read() {
        let gltf = |view: &str, more: &str, prim: &str| {
            with_buffer(r#"{"uri":"data:application/octet-stream;base64,AAAAAAAAAAAAAAAAAACAPwAAAAAAAAAAAAAAAAAAgD8AAAAA","byteLength":36}"#, false)
                .replace(r#""bufferViews":[{"buffer":0,"byteLength":36}]"#, &format!(r#""bufferViews":[{{"buffer":0,"byteLength":36{view}}},{{"buffer":0,"byteLength":36}}]"#))
                .replace(r#""min":[0,0,0]}"#, &format!(r#""min":[0,0,0]}}{more}"#))
                .replace(r#"{"POSITION":0}"#, prim)
        };
        let read = |g: String| crate::model::parse(g.as_bytes(), "a.gltf").map(|m| m.tris.len());
        assert_eq!(read(gltf("", "", r#"{"POSITION":0}"#)), Ok(1));
        assert_eq!(read(gltf(r#","byteStride":12"#, "", r#"{"POSITION":0}"#)), Ok(1));
        let damaged = Err(crate::occt_engine::unreadable());
        let floats = r#",{"bufferView":1,"componentType":5126,"count":3,"type":"SCALAR"}"#;
        let pairs = r#",{"bufferView":1,"componentType":5126,"count":3,"type":"VEC2"}"#;
        let signed = r#",{"bufferView":1,"componentType":5120,"count":3,"type":"VEC2"}"#;
        let cases = [
            ("steps of 4 bytes", gltf(r#","byteStride":4"#, "", r#"{"POSITION":0}"#)),
            ("steps of 8 bytes", gltf(r#","byteStride":8"#, "", r#"{"POSITION":0}"#)),
            ("indices that are not whole", gltf("", floats, r#"{"POSITION":0},"indices":1"#)),
            ("colours of two values", gltf("", pairs, r#"{"POSITION":0,"COLOR_0":1}"#)),
            ("coordinates of signed bytes", gltf("", signed, r#"{"POSITION":0,"TEXCOORD_0":1}"#)),
        ];
        let wrong: Vec<_> = cases.into_iter().map(|(what, g)| (what, std::panic::catch_unwind(|| read(g)))).filter(|(_, r)| r.as_ref().ok() != Some(&damaged)).collect();
        assert!(wrong.is_empty(), "{wrong:?}");
    }

    /// Audit 30/12, N56.4: the numbers of a material were taken as the file writes them, and one
    /// beyond what a number can hold was written "inf" in the GLB exported, which nothing opens.
    #[test]
    fn numbers_of_a_material_within_their_range() {
        for (metal, rough, glow) in [("5", "1e39", "1e39"), ("-1", "-3", "0"), ("1e39", "7", "2")] {
            let material = format!(r#""materials":[{{"pbrMetallicRoughness":{{"metallicFactor":{metal},"roughnessFactor":{rough}}},"emissiveFactor":[0,0.5,1],"extensions":{{"KHR_materials_emissive_strength":{{"emissiveStrength":{glow}}}}}}}],"meshes""#);
            let gltf = triangle("0").replace(r#""meshes""#, &material).replace(r#"{"POSITION":0}"#, r#"{"POSITION":0},"material":0"#);
            let within = |m: &crate::model::Mesh| m.surfaces.iter().all(|s| [s.metallic, s.roughness, s.occlusion].iter().chain(&s.glow).all(|v| (0.0..=1.0).contains(v)));
            // That of the triangle: without normals in its file, the model has a matte one besides.
            let used = |m: &crate::model::Mesh| m.surface.first().and_then(|&k| m.surfaces.get((k as usize).wrapping_sub(1))).copied();
            let m = crate::model::parse(gltf.as_bytes(), "a.gltf").unwrap();
            assert!(!m.surfaces.is_empty() && within(&m), "{metal} {rough} {glow}: {:?}", m.surfaces);
            let glb = crate::model_export::export(&m, crate::model_export::Kind::Glb);
            let back = crate::model::parse(&glb, "a.glb").unwrap();
            assert!(within(&back) && used(&back).is_some() && used(&back) == used(&m), "{:?} {:?}", m.surfaces, back.surfaces);
        }
    }

    /// #178: the data file in the folder above, there for real, is not read; next to the model it is.
    #[test]
    fn data_file_above_not_read() {
        let dir = crate::test_folders::Scratch::new("ecs-gltf-above");
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        let floats: Vec<u8> = [0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0].iter().flat_map(|f| f.to_le_bytes()).collect();
        std::fs::write(dir.join("x.bin"), &floats).unwrap();
        std::fs::write(dir.join("sub/x.bin"), &floats).unwrap();
        let model = dir.join("sub/a.gltf").to_string_lossy().to_string();
        let next = |rel: &str| crate::model::sibling_path(&model, rel).and_then(|p| std::fs::read(p).ok());
        for packed in [false, true] {
            let above = with_buffer(r#"{"uri":"../x.bin","byteLength":36}"#, packed);
            assert_eq!(crate::model::parse_with(above.as_bytes(), &model, &next).unwrap_err(), format!("{}\u{1}../x.bin", super::OUTSIDE_BIN));
            let beside = with_buffer(r#"{"uri":"x.bin","byteLength":36}"#, packed);
            assert_eq!(crate::model::parse_with(beside.as_bytes(), &model, &next).unwrap().tris.len(), 1);
        }
    }

    /// #179: a node with two parents (outside the standard) is placed once, as before, and the
    /// model says so for the viewer, once; reached through one parent only, nothing is said.
    #[test]
    fn node_with_two_parents_warns() {
        let twice = crate::model::parse(triangle("0,1").as_bytes(), "a.gltf").unwrap();
        assert_eq!(twice.tris.len(), 1);
        assert_eq!(twice.warnings, vec![super::NODE_AGAIN]);
        let once = crate::model::parse(triangle("0").as_bytes(), "a.gltf").unwrap();
        assert_eq!(once.tris.len(), 1);
        assert!(once.warnings.is_empty());
        for lang in ["en", "it"] {
            assert_ne!(crate::i18n::I18n::new(lang).t(super::NODE_AGAIN), super::NODE_AGAIN);
        }
    }

    /// #179: Save as… (the picture of the model, `decode_full_noted`) and Export as a 3D model…
    /// (`export_file`) carry the warning of a node with two parents, said of the new file in both
    /// languages; nothing for a model reached through one parent. The exported file has the
    /// part once, as the line says.
    #[test]
    fn node_with_two_parents_said_of_the_new_file() {
        use crate::model_export::{Kind, export_file};
        let none = &|_: &str| None;
        let (twice, once) = (triangle("0,1"), triangle("0"));
        let (picture, notes) = crate::decode::decode_full_noted(twice.as_bytes(), "a.gltf", none).unwrap();
        assert_eq!((picture.width(), &notes), (1920, &vec![super::NODE_AGAIN]));
        assert!(crate::decode::decode_full_noted(once.as_bytes(), "a.gltf", none).unwrap().1.is_empty());
        // What the Save as page reads: the original as `load_original` makes it.
        let mut original = crate::encode::Original::with_meta(picture, &[]);
        original.notes = notes;
        assert_eq!(original.alone().turned(Default::default()).notes, vec![super::NODE_AGAIN]);
        for kind in Kind::ALL {
            let (data, notes) = export_file(twice.as_bytes(), "a.gltf", none, kind, &|_| true, &crate::model_export::Beside { stem: "b", free: &|n| n.to_string() }).unwrap();
            assert_eq!(notes, vec![super::NODE_AGAIN], "{kind:?}");
            let back = crate::model::parse(&data.main, &format!("b.{}", kind.ext())).unwrap();
            assert_eq!((back.tris.len(), back.warnings.len()), (1, 0), "{kind:?}");
            assert!(export_file(once.as_bytes(), "a.gltf", none, kind, &|_| true, &crate::model_export::Beside { stem: "b", free: &|n| n.to_string() }).unwrap().1.is_empty(), "{kind:?}");
        }
        let line = |lang| crate::model::saved_lines(&crate::i18n::I18n::new(lang), "a.gltf", &[super::NODE_AGAIN]);
        assert_eq!(line("en"), ["a.gltf: a part of the model was repeated in a way glTF does not allow; the new file has it only once"]);
        assert_eq!(line("it"), ["a.gltf: una parte del modello era ripetuta in un modo che glTF non permette; il file nuovo la contiene una volta sola"]);
    }

    /// T5 (Piero, 22/11/2026): a .gltf with more triangles than its cap, as its accessors give
    /// them, is refused before its data file is read, with the why; and a GLB the same (its
    /// data is in the file: refused before a triangle is made).
    #[test]
    fn counted_before_the_reading_t5() {
        let n = crate::model_limit::GLTF.max * 3 + 3;
        let body = format!(
            r#""buffers":[{{"uri":"big.bin","byteLength":{len}}}],"bufferViews":[{{"buffer":0,"byteLength":36}},{{"buffer":0,"byteOffset":36,"byteLength":{idx}}}],"accessors":[{{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","max":[1,1,0],"min":[0,0,0]}},{{"bufferView":1,"componentType":5125,"count":{n},"type":"SCALAR"}}],"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}},"indices":1}}]}}],"nodes":[{{"mesh":0}}],"scenes":[{{"nodes":[0]}}],"scene":0"#,
            len = 36 + 4 * n,
            idx = 4 * n
        );
        let gltf = format!(r#"{{"asset":{{"version":"2.0"}},{body}}}"#);
        let asked = std::cell::Cell::new(0);
        let sibling = |_: &str| {
            asked.set(asked.get() + 1);
            None
        };
        let e = super::read(gltf.as_bytes(), &sibling, &Default::default()).unwrap_err();
        assert_eq!((e, asked.get()), (crate::model_limit::GLTF.error(), 0));
        assert_eq!(said(&crate::model_limit::GLTF.error())[0].lines().nth(1), Some("EyeCanSee opens glTF files with up to 20 million triangles, so as not to fill the computer's memory."));
        assert_eq!(said(&crate::model_limit::GLB.error())[1].lines().nth(1), Some("EyeCanSee apre i file GLB fino a 20 milioni di triangoli, per non riempire la memoria del computer."));
    }

    /// T5: the count from the accessors gives what the reading makes: a node met again, strips
    /// and fans, no scene; and on every glTF and GLB under `EYECANSEE_GLTF` (`counted_live`).
    #[test]
    fn counted_as_read_t5() {
        let count = |bytes: &[u8]| super::triangles(&gltf::Gltf::from_slice(bytes).unwrap().document);
        for (what, gltf) in [
            ("twice", triangle("0,1")),
            ("strip", triangle("0").replace(r#""attributes":{"POSITION":0}"#, r#""attributes":{"POSITION":0},"mode":5"#)),
            ("fan", triangle("0").replace(r#""attributes":{"POSITION":0}"#, r#""attributes":{"POSITION":0},"mode":6"#)),
            ("lines", triangle("0").replace(r#""attributes":{"POSITION":0}"#, r#""attributes":{"POSITION":0},"mode":1"#)),
            ("no scene", triangle("0").replace(r#","scenes":[{"nodes":[0]}],"scene":0"#, "")),
        ] {
            let read = crate::model::parse(gltf.as_bytes(), "a.gltf").map_or(0, |m| m.tris.len());
            let lines = what == "lines";
            assert_eq!(count(gltf.as_bytes()), if lines { 0 } else { read }, "{what}");
        }
    }

    /// Audit 27/11, D.1 = S.3 (#178): a "sparse" accessor without a `bufferView` gives `count`
    /// zeros with no data behind them, and the reading reserved them all before any cap. Scaled
    /// down: a cap of 1000 triangles (4000 points offered) and accessors of 5 million: each one
    /// used by a primitive, as positions, normals, colours, coordinates or indices, and the
    /// positions of points and of lines without indices, is refused before it is read.
    #[test]
    fn audit_d1_sparse_accessor() {
        let n = 5_000_000;
        // Sparse index 0 (4 bytes), its value (12 bytes), then the triangle's indices 0 1 2.
        let bytes: Vec<u8> = [0u32.to_le_bytes(), 0f32.to_le_bytes(), 0f32.to_le_bytes(), 0f32.to_le_bytes(), 0u32.to_le_bytes(), 1u32.to_le_bytes(), 2u32.to_le_bytes()].concat();
        let data = base64::engine::general_purpose::STANDARD.encode(&bytes);
        let sparse = |ty: &str, values: usize| format!(r#"{{"componentType":5126,"type":"{ty}","count":{n},"min":[0,0,0],"max":[0,0,0],"sparse":{{"count":1,"indices":{{"bufferView":0,"componentType":5125}},"values":{{"bufferView":1,"byteOffset":{values}}}}}}}"#);
        let small = r#"{"bufferView":3,"componentType":5126,"type":"VEC3","count":3,"min":[0,0,0],"max":[0,0,0]}"#;
        let gltf = |attributes: &str, accessors: &[String], more: &str| {
            format!(
                r#"{{"asset":{{"version":"2.0"}},"buffers":[{{"uri":"data:application/octet-stream;base64,{data}","byteLength":28}},{{"uri":"data:application/octet-stream;base64,{floats}","byteLength":36}}],"bufferViews":[{{"buffer":0,"byteLength":4}},{{"buffer":0,"byteOffset":4,"byteLength":12}},{{"buffer":0,"byteOffset":16,"byteLength":12}},{{"buffer":1,"byteLength":36}}],"accessors":[{}],"meshes":[{{"primitives":[{{"attributes":{{{attributes}}}{more}}}]}}],"nodes":[{{"mesh":0}}],"scenes":[{{"nodes":[0]}}],"scene":0}}"#,
                accessors.join(","),
                floats = base64::engine::general_purpose::STANDARD.encode([0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0].iter().flat_map(|f| f.to_le_bytes()).collect::<Vec<u8>>())
            )
        };
        let indices = r#"{"bufferView":2,"componentType":5125,"type":"SCALAR","count":3}"#.to_string();
        let sparse_indices = format!(r#"{{"componentType":5125,"type":"SCALAR","count":{n},"sparse":{{"count":1,"indices":{{"bufferView":0,"componentType":5125}},"values":{{"bufferView":2}}}}}}"#);
        let cases = [
            ("positions", gltf(r#""POSITION":0"#, &[sparse("VEC3", 0), indices.clone()], r#","indices":1"#)),
            ("normals", gltf(r#""POSITION":0,"NORMAL":1"#, &[small.to_string(), sparse("VEC3", 0)], "")),
            ("colours", gltf(r#""POSITION":0,"COLOR_0":1"#, &[small.to_string(), sparse("VEC3", 0)], "")),
            ("coordinates", gltf(r#""POSITION":0,"TEXCOORD_0":1"#, &[small.to_string(), sparse("VEC2", 4).replace("[0,0,0]", "[0,0]")], "")),
            ("indices", gltf(r#""POSITION":0"#, &[small.to_string(), sparse_indices], r#","indices":1"#)),
            ("points", gltf(r#""POSITION":0"#, &[sparse("VEC3", 0)], r#","mode":0"#)),
            ("lines", gltf(r#""POSITION":0"#, &[sparse("VEC3", 0)], r#","mode":1"#)),
        ];
        let limit = crate::model_limit::Limit { max: 1000, format: "gltf" };
        let none: crate::model::Sibling = &|_| None;
        for (what, gltf) in cases {
            assert!(gltf::Gltf::from_slice(gltf.as_bytes()).is_ok(), "{what}: the library takes it");
            let (r, peak) = crate::test_alloc::peak(|| super::read_plain(gltf.as_bytes(), none, limit).map(|m| m.tris.len()));
            assert!(r.is_err(), "{what}: {r:?}");
            assert!(peak < 1 << 20, "{what}: {peak} bytes held for accessors of {n} items ({:?})", r);
        }
    }

    /// Audit 27/11, D.1, what was left (#178): every accessor within what a model may bring, a
    /// primitive whose points, normals, colours and coordinates are all "sparse" without data
    /// behind them collected some 3.5 GB of zeros from a .gltf of 1 KB, and opened. Scaled: a cap
    /// of 200 000 triangles (800 000 points offered), accessors of 799 000. The same counts with
    /// their data in the file still open; with more indices than the model may then bring, they
    /// are refused before they are read, not after.
    #[test]
    fn audit_d1_sparse_attributes_together() {
        let n = 799_000usize;
        let limit = crate::model_limit::Limit { max: 200_000, format: "gltf" };
        // Sparse index 0 (4 bytes), its value (12 bytes), then the triangle's indices 0 1 2.
        let small: Vec<u8> = [0u32.to_le_bytes(), 0f32.to_le_bytes(), 0f32.to_le_bytes(), 0f32.to_le_bytes(), 0u32.to_le_bytes(), 1u32.to_le_bytes(), 2u32.to_le_bytes()].concat();
        let data = base64::engine::general_purpose::STANDARD.encode(&small);
        let attributes = [("POSITION", "VEC3", 12), ("NORMAL", "VEC3", 12), ("COLOR_0", "VEC3", 12), ("TEXCOORD_0", "VEC2", 8)];
        let min_max = |k: usize| if k == 0 { r#","min":[0,0,0],"max":[0,0,0]"# } else { "" };
        // `backed`: the attributes' data in data.bin (and the indices, `indices` of them).
        let gltf = |backed: bool, indices: usize| {
            let mut views = vec![r#"{"buffer":0,"byteLength":4}"#.to_string(), r#"{"buffer":0,"byteOffset":4,"byteLength":12}"#.to_string(), r#"{"buffer":0,"byteOffset":16,"byteLength":12}"#.to_string()];
            let mut accessors = Vec::new();
            let mut at = 0;
            for (k, (_, ty, size)) in attributes.iter().enumerate() {
                if backed {
                    views.push(format!(r#"{{"buffer":1,"byteOffset":{at},"byteLength":{}}}"#, n * size));
                    accessors.push(format!(r#"{{"bufferView":{},"componentType":5126,"type":"{ty}","count":{n}{}}}"#, views.len() - 1, min_max(k)));
                    at += n * size;
                } else {
                    accessors.push(format!(r#"{{"componentType":5126,"type":"{ty}","count":{n}{},"sparse":{{"count":1,"indices":{{"bufferView":0,"componentType":5125}},"values":{{"bufferView":1}}}}}}"#, min_max(k)));
                }
            }
            if indices > 3 {
                views.push(format!(r#"{{"buffer":1,"byteOffset":{at},"byteLength":{}}}"#, 4 * indices));
                at += 4 * indices;
            }
            let view = if indices > 3 { views.len() - 1 } else { 2 };
            accessors.push(format!(r#"{{"bufferView":{view},"componentType":5125,"type":"SCALAR","count":{indices}}}"#));
            let names: Vec<String> = attributes.iter().enumerate().map(|(k, (name, _, _))| format!(r#""{name}":{k}"#)).collect();
            let bin = if at > 0 { format!(r#",{{"uri":"data.bin","byteLength":{at}}}"#) } else { String::new() };
            let json = format!(
                r#"{{"asset":{{"version":"2.0"}},"buffers":[{{"uri":"data:application/octet-stream;base64,{data}","byteLength":28}}{bin}],"bufferViews":[{}],"accessors":[{}],"meshes":[{{"primitives":[{{"attributes":{{{}}},"indices":{}}}]}}],"nodes":[{{"mesh":0}}],"scenes":[{{"nodes":[0]}}],"scene":0}}"#,
                views.join(","),
                accessors.join(","),
                names.join(","),
                attributes.len()
            );
            (json, vec![0u8; at])
        };
        let mut wrong = Vec::new();
        for (what, backed, indices) in [("zeros", false, 3), ("backed", true, 3), ("backed, more indices", true, 3 * limit.max)] {
            let (json, bin) = gltf(backed, indices);
            assert!(gltf::Gltf::from_slice(json.as_bytes()).is_ok(), "{what}: the library takes it");
            let sibling = |uri: &str| (uri == "data.bin").then(|| bin.clone());
            let (r, peak) = crate::test_alloc::peak(|| super::read_plain(json.as_bytes(), &sibling, limit).map(|m| m.tris.len()));
            println!("{what}: {r:?}, {peak} bytes ({} of data.bin)", bin.len());
            let right = match what {
                "zeros" => r.as_ref().is_err_and(|e| e.starts_with("error-model-needs-too-much-memory")) && peak < 1 << 20,
                "backed" => r.is_ok(),
                // Only the copy of data.bin the reading is given, and the one it keeps.
                _ => r.as_ref().is_err_and(|e| e.starts_with("error-model-needs-too-much-memory")) && peak < 2 * bin.len() + (1 << 20),
            };
            if !right {
                wrong.push(format!("{what}: {r:?}, {peak} bytes"));
            }
        }
        assert!(wrong.is_empty(), "{wrong:?}");
    }

    /// Audit 27/11, D.1, what was left (#178): the zeros of a "sparse" accessor without data,
    /// each placement of its mesh within what the file may unpack to (16 MB for a small file),
    /// but `Builder` keeps the points of every placement: two nodes placing a mesh of 1.3
    /// million such points (15.6 MB of zeros each) opened from a .gltf of 1 KB, and as many
    /// nodes as a model may bring points held some 960 MB of them.
    #[test]
    fn audit_d1_sparse_zeros_placed_again() {
        let n = 1_300_000;
        let small: Vec<u8> = [0u32.to_le_bytes(), 0f32.to_le_bytes(), 0f32.to_le_bytes(), 0f32.to_le_bytes(), 0u32.to_le_bytes(), 1u32.to_le_bytes(), 2u32.to_le_bytes()].concat();
        let data = base64::engine::general_purpose::STANDARD.encode(&small);
        let nodes = [r#"{"mesh":0}"#; 2].join(",");
        let json = format!(
            r#"{{"asset":{{"version":"2.0"}},"buffers":[{{"uri":"data:application/octet-stream;base64,{data}","byteLength":28}}],"bufferViews":[{{"buffer":0,"byteLength":4}},{{"buffer":0,"byteOffset":4,"byteLength":12}},{{"buffer":0,"byteOffset":16,"byteLength":12}}],"accessors":[{{"componentType":5126,"type":"VEC3","count":{n},"min":[0,0,0],"max":[0,0,0],"sparse":{{"count":1,"indices":{{"bufferView":0,"componentType":5125}},"values":{{"bufferView":1}}}}}},{{"bufferView":2,"componentType":5125,"type":"SCALAR","count":3}}],"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}},"indices":1}}]}}],"nodes":[{nodes}],"scenes":[{{"nodes":[0,1]}}],"scene":0}}"#
        );
        let limit = crate::model_limit::Limit { max: 2_000_000, format: "gltf" };
        let none: crate::model::Sibling = &|_| None;
        let (r, peak) = crate::test_alloc::peak(|| super::read_plain(json.as_bytes(), none, limit).map(|m| m.tris.len()));
        assert!(r.as_ref().is_err_and(|e| e.starts_with(crate::model_limit::MEMORY)) && peak < 1 << 20, "{r:?}, {peak} bytes held for the zeros of two placements");
    }

    /// `reading_fits` refuses no model at the cap of its format (headers alone, no data read):
    /// 20 million triangles with three points of their own each, or with shared points and
    /// indices, every attribute read, as a .gltf and as a GLB; nor a strip of as many.
    #[test]
    fn reading_fits_models_at_the_cap() {
        let doc = |points: usize, indices: Option<usize>, mode: u32| {
            let attributes = [("POSITION", "VEC3", 12), ("NORMAL", "VEC3", 12), ("COLOR_0", "VEC3", 12), ("TEXCOORD_0", "VEC2", 8)];
            let mut views = Vec::new();
            let mut accessors = Vec::new();
            let mut at = 0;
            for (k, (_, ty, size)) in attributes.iter().enumerate() {
                views.push(format!(r#"{{"buffer":0,"byteOffset":{at},"byteLength":{}}}"#, points * size));
                let min_max = if k == 0 { r#","min":[0,0,0],"max":[1,1,1]"# } else { "" };
                accessors.push(format!(r#"{{"bufferView":{k},"componentType":5126,"type":"{ty}","count":{points}{min_max}}}"#));
                at += points * size;
            }
            let indices = indices.map_or(String::new(), |n| {
                views.push(format!(r#"{{"buffer":0,"byteOffset":{at},"byteLength":{}}}"#, 4 * n));
                accessors.push(format!(r#"{{"bufferView":4,"componentType":5125,"type":"SCALAR","count":{n}}}"#));
                at += 4 * n;
                r#","indices":4"#.to_string()
            });
            let json = format!(
                r#"{{"asset":{{"version":"2.0"}},"buffers":[{{"uri":"data.bin","byteLength":{at}}}],"bufferViews":[{}],"accessors":[{}],"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0,"NORMAL":1,"COLOR_0":2,"TEXCOORD_0":3}}{indices},"mode":{mode}}}]}}],"nodes":[{{"mesh":0}}],"scenes":[{{"nodes":[0]}}],"scene":0}}"#,
                views.join(","),
                accessors.join(",")
            );
            (gltf::Gltf::from_slice(json.as_bytes()).unwrap().document, json.len() + at)
        };
        let n = crate::model_limit::GLTF.max;
        for limit in [crate::model_limit::GLTF, crate::model_limit::GLB] {
            for (what, points, indices, mode) in [("points of their own", 3 * n, None, 4), ("shared points", n / 2, Some(3 * n), 4), ("strip", n + 2, None, 5)] {
                let (doc, held) = doc(points, indices, mode);
                assert_eq!(super::counts_fit(&doc, limit), Ok(()), "{what}");
                assert_eq!(super::reading_fits(&doc, limit, held), Ok(()), "{what}");
            }
        }
    }

    /// Audit 27/11, S.10 a (#178): the pictures of the materials were all read and decoded at
    /// once (in parallel, up to 512 MB each) before the cap of `MAX_TEXTURES` left out those
    /// beyond. A .gltf with 66 pictures in the files next to it: no more than 64 are read.
    #[test]
    fn audit_s10a_pictures_up_to_the_cap() {
        let floats: Vec<u8> = [0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0].iter().flat_map(|f| f.to_le_bytes()).collect();
        let data = base64::engine::general_purpose::STANDARD.encode(floats);
        let n = 66;
        let list = |f: &dyn Fn(usize) -> String| (0..n).map(f).collect::<Vec<_>>().join(",");
        let gltf = format!(
            r#"{{"asset":{{"version":"2.0"}},"buffers":[{{"uri":"data:application/octet-stream;base64,{data}","byteLength":60}}],"bufferViews":[{{"buffer":0,"byteLength":36}},{{"buffer":0,"byteOffset":36,"byteLength":24}}],"accessors":[{{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","max":[1,1,0],"min":[0,0,0]}},{{"bufferView":1,"componentType":5126,"count":3,"type":"VEC2"}}],"images":[{}],"textures":[{}],"materials":[{}],"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0,"TEXCOORD_0":1}},"material":0}}]}}],"nodes":[{{"mesh":0}}],"scenes":[{{"nodes":[0]}}],"scene":0}}"#,
            list(&|i| format!(r#"{{"uri":"p{i}.png"}}"#)),
            list(&|i| format!(r#"{{"source":{i}}}"#)),
            list(&|i| format!(r#"{{"pbrMetallicRoughness":{{"baseColorTexture":{{"index":{i}}}}}}}"#)),
        );
        let mut png = Vec::new();
        image::RgbaImage::from_pixel(2, 2, image::Rgba([0, 0, 255, 255])).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let asked = std::sync::atomic::AtomicUsize::new(0);
        let sibling = |_: &str| {
            asked.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            Some(png.clone())
        };
        let m = super::read(gltf.as_bytes(), &sibling, &Default::default()).unwrap();
        assert_eq!(m.textures.len(), crate::model::MAX_TEXTURES);
        assert!(m.pictures_cut.contains(&crate::model_export::LOST_LEFT_OUT));
        let asked = asked.load(std::sync::atomic::Ordering::Relaxed);
        assert!(asked <= crate::model::MAX_TEXTURES, "{asked} pictures read for {} kept", crate::model::MAX_TEXTURES);
    }

    /// Audit 27/11, S.10 a: the time the pictures of every GLB under `EYECANSEE_GLTF` take to
    /// decode, one by one, and so all at once (one a core, before) and `PICTURES_AT_ONCE` at a time.
    #[test]
    #[ignore = "models of your own: EYECANSEE_GLTF"]
    fn pictures_time_live() {
        let dir = std::env::var("EYECANSEE_GLTF").expect("EYECANSEE_GLTF");
        let mut stack = vec![std::path::PathBuf::from(dir)];
        while let Some(d) = stack.pop() {
            for f in std::fs::read_dir(&d).unwrap().flatten() {
                let path = f.path();
                if path.is_dir() {
                    stack.push(path);
                    continue;
                }
                if !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("glb")) {
                    continue;
                }
                let Ok(g) = gltf::Gltf::from_slice(&std::fs::read(&path).unwrap()) else { continue };
                let Some(blob) = g.blob.as_deref() else { continue };
                let times: Vec<f64> = g
                    .document
                    .images()
                    .filter_map(|img| match img.source() {
                        gltf::image::Source::View { view, .. } => blob.get(view.offset()..view.offset() + view.length()),
                        _ => None,
                    })
                    .map(|bytes| {
                        let t = std::time::Instant::now();
                        let _ = image::load_from_memory(bytes).map(|i| i.to_rgba8());
                        t.elapsed().as_secs_f64()
                    })
                    .collect();
                if times.len() < 2 {
                    continue;
                }
                let most = |t: &[f64]| t.iter().copied().fold(0.0, f64::max);
                let at_once: f64 = times.chunks(super::PICTURES_AT_ONCE).map(most).sum();
                println!("PICTURES {}: {} pictures, all at once {:.2} s, {} at a time {:.2} s, one by one {:.2} s", path.display(), times.len(), most(&times), super::PICTURES_AT_ONCE, at_once, times.iter().sum::<f64>());
            }
        }
    }

    /// `counted_as_read_t5` on real files: every .glb and .gltf under `EYECANSEE_GLTF`, the count
    /// never below the triangles read (dropped ones only make it higher) when the file has only
    /// triangles.
    #[test]
    #[ignore = "models of your own: EYECANSEE_GLTF"]
    fn counted_live() {
        let root = std::path::PathBuf::from(std::env::var("EYECANSEE_GLTF").expect("EYECANSEE_GLTF"));
        let mut dirs = vec![root];
        while let Some(dir) = dirs.pop() {
            for e in std::fs::read_dir(&dir).unwrap().flatten() {
                let path = e.path();
                if path.is_dir() {
                    dirs.push(path);
                    continue;
                }
                let ext = path.extension().and_then(|x| x.to_str()).unwrap_or("").to_ascii_lowercase();
                if !["glb", "gltf"].contains(&ext.as_str()) {
                    continue;
                }
                let bytes = std::fs::read(&path).unwrap();
                let folder = path.parent().unwrap().to_path_buf();
                let sibling = move |uri: &str| std::fs::read(folder.join(crate::model::percent_decoded(uri).unwrap_or_else(|| uri.to_string()))).ok();
                let plain = crate::model_gltf_unpack::plain(&bytes, &sibling, &Default::default()).ok().flatten().unwrap_or_else(|| bytes.clone());
                let Ok(g) = gltf::Gltf::from_slice(&plain) else { continue };
                let read = super::read(&bytes, &sibling, &Default::default()).map(|m| m.tris.len());
                // Audit 27/11, D.1: the memory of the reading counted before refuses no real file.
                assert!(!read.as_ref().is_err_and(|e| e.starts_with(crate::model_limit::MEMORY)), "{}: {read:?}", path.display());
                let read = read.unwrap_or(0);
                let counted = super::triangles(&g.document);
                println!("{}: counted {counted}, read {read}", path.display());
                // Lines and points are made solid too, under a cap of their own (`model_lines::fits`).
                use gltf::mesh::Mode;
                let only_triangles = g.document.meshes().flat_map(|m| m.primitives().collect::<Vec<_>>()).all(|p| matches!(p.mode(), Mode::Triangles | Mode::TriangleStrip | Mode::TriangleFan));
                assert!(counted >= read || !only_triangles, "{}", path.display());
                // Audit 27/11, D.1: the counts before the reading refuse no real file.
                let limit = if plain.starts_with(b"glTF") { crate::model_limit::GLB } else { crate::model_limit::GLTF };
                assert_eq!(crate::model_lines::fits(super::lines_and_points(&g.document), limit), Ok(()), "{}", path.display());
                assert_eq!(super::accessors_fit(&g.document, limit), Ok(()), "{}", path.display());
            }
        }
    }

    /// Audit 6.6: a chain of nodes, each one with the next as its child twice (`gltf` accepts a
    /// node with more than one parent), and a triangle on the last: with 60 of them 2^60 visits in
    /// a .gltf of a few hundred bytes. Every node is placed once; without that these 18 make
    /// 131 072 triangles, and the test fails at once.
    #[test]
    fn audit_6_6_gltf_node() {
        let levels = 18;
        let nodes: Vec<String> = (1..=levels).map(|k| if k < levels { format!(r#"{{"children":[{k},{k}]}}"#) } else { r#"{"mesh":0}"#.into() }).collect();
        let corners: Vec<u8> = [0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0].iter().flat_map(|f| f.to_le_bytes()).collect();
        let data = base64::engine::general_purpose::STANDARD.encode(corners);
        let gltf = format!(
            r#"{{"asset":{{"version":"2.0"}},"buffers":[{{"uri":"data:application/octet-stream;base64,{data}","byteLength":36}}],"bufferViews":[{{"buffer":0,"byteLength":36}}],"accessors":[{{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","max":[1,1,0],"min":[0,0,0]}}],"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}}}}]}}],"scenes":[{{"nodes":[0]}}],"scene":0,"nodes":[{}]}}"#,
            nodes.join(",")
        );
        let m = crate::model::parse(gltf.as_bytes(), "a.gltf").unwrap();
        assert_eq!((m.tris.len(), m.warnings), (1, vec![super::NODE_AGAIN]));
    }

    /// Audit 6.16: a "specular-glossiness" material (KHR_materials_pbrSpecularGlossiness, older
    /// exporters) gives its colour and its picture (`diffuse`), and how glossy it is; they were
    /// left out, the model grey and matte.
    #[test]
    fn audit_6_16_specular_glossiness() {
        let floats: Vec<u8> = [0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0].iter().flat_map(|f| f.to_le_bytes()).collect();
        let data = base64::engine::general_purpose::STANDARD.encode(floats);
        let mut png = Vec::new();
        image::RgbaImage::from_pixel(2, 2, image::Rgba([0, 0, 255, 255])).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let png = base64::engine::general_purpose::STANDARD.encode(png);
        let gltf = |diffuse: &str| {
            format!(
                r#"{{"asset":{{"version":"2.0"}},"extensionsUsed":["KHR_materials_pbrSpecularGlossiness"],"buffers":[{{"uri":"data:application/octet-stream;base64,{data}","byteLength":60}}],"bufferViews":[{{"buffer":0,"byteLength":36}},{{"buffer":0,"byteOffset":36,"byteLength":24}}],"accessors":[{{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","max":[1,1,0],"min":[0,0,0]}},{{"bufferView":1,"componentType":5126,"count":3,"type":"VEC2"}}],"images":[{{"uri":"data:image/png;base64,{png}"}}],"textures":[{{"source":0}}],"materials":[{{"extensions":{{"KHR_materials_pbrSpecularGlossiness":{{{diffuse},"glossinessFactor":0.75}}}}}}],"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0,"TEXCOORD_0":1}},"material":0}}]}}],"nodes":[{{"mesh":0}}],"scenes":[{{"nodes":[0]}}],"scene":0}}"#
            )
        };
        let red = crate::model::parse(gltf(r#""diffuseFactor":[1,0,0,1]"#).as_bytes(), "a.gltf").unwrap();
        assert_eq!(red.colors, [[255, 0, 0]], "the diffuse colour");
        let s = red.surfaces.get(red.surface.first().map_or(0, |&k| k as usize).wrapping_sub(1)).copied().unwrap_or_default();
        assert!((s.roughness - 0.25).abs() < 1e-6 && s.metallic == 0.0, "glossiness 0.75 is roughness 0.25: {s:?}");
        let pictured = crate::model::parse(gltf(r#""diffuseTexture":{"index":0}"#).as_bytes(), "a.gltf").unwrap();
        assert_eq!((pictured.textures.len(), pictured.tex.clone()), (1, vec![1]), "the diffuse picture");
    }
}
