//! Collada (DAE, and ZAE: zipped): the visual scene's nodes with their transforms, the meshes
//! they place (triangles, polylists, polygons, strips, fans; also skinned ones in their rest
//! pose) and the diffuse colours of the bound materials or of the vertices, or their pictures
//! (next to the file, or inside the ZAE).
// ponytail: polygons become fans, right for convex ones; concave ones may cover their notches

use std::collections::HashMap;

use roxmltree::Node;

use crate::model::{Builder, IDENTITY, Mat4, Mesh, Sibling, apply, mul, rotation};
use crate::model_3mf::Local;

/// Nodes inside nodes (and instanced nodes); deeper is a loop.
const MAX_DEPTH: u32 = 64;
/// A picture inside a ZAE: larger is refused (a zip can unpack to far more than it weighs).
const MAX_PICTURE: u64 = 256 << 20;

/// What a material shows: its colour, or its picture (`Builder::texture`) with white.
type Look = (Option<[u8; 3]>, u16);
/// The numbers of a `<source>` and its stride.
type Source = std::rc::Rc<(Vec<f32>, usize)>;

pub fn read(bytes: &[u8], zipped: bool, sibling: Sibling, unpacked: &crate::model_3mf::Unpacked) -> Result<Mesh, String> {
    read_up_to(bytes, zipped, sibling, unpacked, crate::model_limit::COLLADA)
}

/// `read`, the parts placed within `cap` (the format's, or a smaller one in the tests).
fn read_up_to(bytes: &[u8], zipped: bool, sibling: Sibling, unpacked: &crate::model_3mf::Unpacked, cap: crate::model_limit::Limit) -> Result<Mesh, String> {
    let text = if zipped { crate::model_3mf::unzipped(bytes, ".dae", unpacked)? } else { crate::model_3mf::text(bytes) };
    let doc = crate::model_3mf::parse_xml(&text, crate::model_limit::COLLADA)?;
    // Several elements may share an id (an effect named as its geometry): all kept, by kind.
    let mut ids: HashMap<&str, Vec<Node>> = HashMap::new();
    for n in doc.descendants() {
        if let Some(id) = n.attribute("id") {
            ids.entry(id).or_default().push(n);
        }
    }
    let z_up = doc.descendants().find(|n| n.has_tag_name_local("up_axis")).and_then(|n| n.text()).is_some_and(|t| t.trim() == "Z_UP");
    let mut b = Builder::up_to(cap);
    // In a ZAE the pictures are in the zip, by their path or just their name.
    let in_zip = |name: &str| {
        use std::io::Read;
        let name = crate::model::percent_decoded(name)?.replace('\\', "/");
        let name = name.trim_start_matches("./");
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).ok()?;
        let entry = zip.file_names().find(|f| *f == name || f.ends_with(&format!("/{name}")))?.to_string();
        unpacked.read(zip.by_name(&entry).ok()?.take(MAX_PICTURE)).ok()
    };
    let next: Sibling = if zipped { &in_zip } else { sibling };
    let mut dae = Dae { b: &mut b, ids: &ids, sibling: next, looks: HashMap::new() };
    let scene = doc.descendants().find(|n| n.has_tag_name_local("instance_visual_scene")).and_then(|i| dae.target(i, "url", "visual_scene"));
    let scene = scene.or_else(|| doc.descendants().find(|n| n.has_tag_name_local("visual_scene")));
    match scene {
        Some(s) => {
            for n in s.children().filter(|n| n.has_tag_name_local("node")) {
                dae.node(n, &IDENTITY, 0)?;
            }
        }
        None => {
            for g in doc.descendants().filter(|n| n.has_tag_name_local("geometry")) {
                dae.geometry(g, &IDENTITY, &HashMap::new())?;
            }
        }
    }
    unpacked.check()?;
    b.finish(z_up)
}

fn tagged<'a>(n: Node<'a, 'a>, tag: &'a str) -> impl Iterator<Item = Node<'a, 'a>> {
    n.children().filter(move |c| c.has_tag_name_local(tag))
}

/// Also with decimal commas, written by some exporters in Italian or German.
fn floats(n: Node) -> Vec<f32> {
    n.text().unwrap_or("").split_whitespace().map(|s| s.parse().or_else(|_| s.replace(',', ".").parse()).unwrap_or(f32::NAN)).collect()
}

fn ints(n: Node) -> Vec<u32> {
    n.text().unwrap_or("").split_whitespace().map(|s| s.parse().unwrap_or(u32::MAX)).collect()
}

/// A transform element as a column-major matrix.
fn transform(n: Node) -> Option<Mat4> {
    transform_named(n, n.tag_name().name())
}

/// The numbers of `n` read as the transform `kind` (matrix, translate, scale, rotate).
fn transform_named(n: Node, kind: &str) -> Option<Mat4> {
    let v = floats(n);
    let mut m = IDENTITY;
    match kind {
        // Row-major in the file.
        "matrix" if v.len() == 16 => m = std::array::from_fn(|c| std::array::from_fn(|r| v[r * 4 + c])),
        "translate" if v.len() == 3 => m[3] = [v[0], v[1], v[2], 1.0],
        "scale" if v.len() == 3 => (0..3).for_each(|k| m[k][k] = v[k]),
        "rotate" if v.len() == 4 => m = rotation([v[0], v[1], v[2]], v[3].to_radians()),
        _ => return None,
    }
    Some(m)
}

struct Dae<'a, 'd> {
    b: &'a mut Builder,
    ids: &'a HashMap<&'d str, Vec<Node<'d, 'd>>>,
    sibling: Sibling<'a>,
    /// The look of each material, read once however many instances bind it (audit 27/11, D.6).
    looks: HashMap<roxmltree::NodeId, Option<Look>>,
}

impl<'d> Dae<'_, 'd> {
    /// The element an attribute points to (`#id`), of the kind `tag` when several share the id.
    fn target(&self, n: Node, attr: &str, tag: &str) -> Option<Node<'d, 'd>> {
        let all = self.ids.get(n.attribute(attr)?.trim_start_matches('#'))?;
        all.iter().find(|e| e.tag_name().name() == tag).or(all.first()).copied()
    }

    fn node(&mut self, n: Node<'d, 'd>, parent: &Mat4, depth: u32) -> Result<(), String> {
        if depth > MAX_DEPTH {
            return Err("nodes nested too deep".into());
        }
        self.b.visit()?;
        // The text of each child is read as a transform, at each visit (audit 27/11, D.6).
        self.b.work(n.children().map(|c| c.text().map_or(0, str::len) + 1).sum())?;
        let m = n.children().filter_map(transform).fold(*parent, |acc, t| mul(&acc, &t));
        for c in n.children() {
            match c.tag_name().name() {
                "node" => self.node(c, &m, depth + 1)?,
                "instance_node" => {
                    if let Some(t) = self.target(c, "url", "node") {
                        self.node(t, &m, depth + 1)?;
                    }
                }
                "instance_geometry" | "instance_controller" => {
                    let mut g = self.target(c, "url", if c.tag_name().name() == "instance_geometry" { "geometry" } else { "controller" });
                    let target = g;
                    let mut place = m;
                    // A skin names the mesh it deforms, placed first by its bind shape matrix
                    // (the rest pose, with the skeleton as it was bound).
                    if let Some(skin) = g.and_then(|g| g.descendants().find(|s| s.has_tag_name_local("skin"))) {
                        g = self.target(skin, "source", "geometry");
                        if let Some(bind) = tagged(skin, "bind_shape_matrix").next().and_then(|b| transform_named(b, "matrix")) {
                            place = mul(&m, &bind);
                        }
                    }
                    // Searched for its skin at each placement: counted here when `geometry` does not.
                    if let Some(t) = target.filter(|t| g.map(|g| g.id()) != Some(t.id())) {
                        self.b.work(t.range().len())?;
                    }
                    if let Some(g) = g {
                        let bound = self.bound_looks(c)?;
                        self.geometry(g, &place, &bound)?;
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// The look of each material symbol of an instance.
    fn bound_looks(&mut self, inst: Node) -> Result<HashMap<String, Look>, String> {
        self.b.work(inst.range().len())?;
        let materials: Vec<(String, Node)> = inst.descendants().filter(|n| n.has_tag_name_local("instance_material")).filter_map(|i| Some((i.attribute("symbol")?.to_string(), self.target(i, "target", "material")?))).collect();
        let mut bound = HashMap::new();
        for (symbol, m) in materials {
            bound.extend(self.material_look(m)?.map(|look| (symbol, look)));
        }
        Ok(bound)
    }

    fn material_look(&mut self, material: Node) -> Result<Option<Look>, String> {
        if let Some(&look) = self.looks.get(&material.id()) {
            return Ok(look);
        }
        self.b.work(material.range().len())?;
        let effect = material.descendants().find(|n| n.has_tag_name_local("instance_effect")).and_then(|i| self.target(i, "url", "effect"));
        // Gone over for each material that names it (audit 30/12, C30b.d2), four times for a picture.
        self.b.work(effect.map_or(0, |e| e.range().len().saturating_mul(4)))?;
        let look = effect.and_then(|e| self.read_look(e));
        self.looks.insert(material.id(), look);
        Ok(look)
    }

    fn read_look(&mut self, effect: Node) -> Option<Look> {
        let diffuse = effect.descendants().find(|n| n.has_tag_name_local("diffuse"))?;
        if let Some(file) = self.picture(effect, diffuse) {
            let tex = self.b.texture_file(&file, self.sibling);
            if tex > 0 {
                return Some((Some([255; 3]), tex));
            }
        }
        let c = floats(tagged(diffuse, "color").next()?);
        (c.len() >= 3).then(|| (Some([c[0], c[1], c[2]].map(|v| (v.clamp(0.0, 1.0) * 255.0) as u8)), 0))
    }

    /// The file of the diffuse picture: `<texture>` names a sampler, which names a surface (1.4),
    /// which names an image; or the image directly.
    fn picture(&self, effect: Node, diffuse: Node) -> Option<String> {
        let mut name = tagged(diffuse, "texture").next()?.attribute("texture")?;
        for _ in 0..2 {
            let Some(param) = effect.descendants().find(|n| n.has_tag_name_local("newparam") && n.attribute("sid") == Some(name)) else { break };
            name = param.descendants().find(|n| matches!(n.tag_name().name(), "source" | "init_from" | "instance_image")).and_then(|n| n.text().map(str::trim).or(n.attribute("url")))?.trim_start_matches('#');
        }
        let image = self.ids.get(name)?.iter().find(|n| n.tag_name().name() == "image")?;
        // 1.4: <init_from>file</init_from>; 1.5: <init_from><ref>file</ref></init_from>.
        let file = image.descendants().filter(|n| matches!(n.tag_name().name(), "init_from" | "ref")).find_map(|n| n.text().map(str::trim).filter(|t| !t.is_empty()))?;
        Some(file.trim_start_matches("file://").to_string())
    }

    /// The numbers of a `<source>`, by groups of its accessor's stride: read once for each
    /// placement of geometry `g` (`read`, by the source), however many of its primitives use
    /// it; one outside `g` counted as work (audit 27/11, D.6).
    fn source(&mut self, input: Node, g: Node, read: &mut HashMap<roxmltree::NodeId, Option<Source>>) -> Result<Option<Source>, String> {
        let Some(s) = self.target(input, "source", "source") else { return Ok(None) };
        if let Some(done) = read.get(&s.id()) {
            return Ok(done.clone());
        }
        let (inner, outer) = (s.range(), g.range());
        if inner.start < outer.start || inner.end > outer.end {
            self.b.work(inner.len())?;
        }
        let numbers = s.descendants().find(|n| n.has_tag_name_local("float_array")).map(|f| {
            let stride = s.descendants().find(|n| n.has_tag_name_local("accessor")).and_then(|a| a.attribute("stride")?.parse().ok()).unwrap_or(3usize).max(1);
            Source::new((floats(f), stride))
        });
        read.insert(s.id(), numbers.clone());
        Ok(numbers)
    }

    fn geometry(&mut self, g: Node<'d, 'd>, m: &Mat4, bound: &HashMap<String, Look>) -> Result<(), String> {
        // Gone over again at each placement, whatever it brings (audit 27/11, D.6).
        self.b.work(g.range().len())?;
        let Some(mesh) = tagged(g, "mesh").next() else { return Ok(()) };
        let Some(vertices) = tagged(mesh, "vertices").next() else { return Ok(()) };
        let semantic = |n: Node<'d, 'd>, s: &str| tagged(n, "input").find(|i| i.attribute("semantic") == Some(s));
        let mut read = HashMap::new();
        let Some(position) = semantic(vertices, "POSITION").map(|i| self.source(i, g, &mut read)).transpose()?.flatten() else { return Ok(()) };
        let (p, stride) = (&position.0, position.1);
        let pos: Vec<[f32; 3]> = p.chunks(stride).filter(|c| c.len() >= 3).map(|c| apply(m, [c[0], c[1], c[2]])).collect();
        let vertex_colors = semantic(vertices, "COLOR").map(|i| self.source(i, g, &mut read)).transpose()?.flatten();
        let (mut tris, mut colors, mut uv) = (Vec::new(), Vec::new(), Vec::new());
        for prim in mesh.children().filter(|n| matches!(n.tag_name().name(), "triangles" | "polylist" | "polygons" | "tristrips" | "trifans")) {
            let inputs: Vec<Node> = tagged(prim, "input").collect();
            let offset = |i: &Node| i.attribute("offset").and_then(|o| o.parse::<usize>().ok()).unwrap_or(0);
            let step = inputs.iter().map(|i| offset(i).saturating_add(1)).max().unwrap_or(1);
            let Some(vin) = inputs.iter().find(|i| i.attribute("semantic") == Some("VERTEX")) else { continue };
            let color_in = inputs.iter().find(|i| i.attribute("semantic") == Some("COLOR"));
            let own_colors = color_in.map(|c| self.source(*c, g, &mut read)).transpose()?.flatten();
            let colors_src = own_colors.zip(color_in.map(offset)).or_else(|| vertex_colors.clone().map(|s| (s, offset(vin))));
            let (material, tex) = prim.attribute("material").and_then(|s| bound.get(s)).copied().unwrap_or_default();
            let coords_in = inputs.iter().find(|i| i.attribute("semantic") == Some("TEXCOORD")).filter(|_| tex > 0);
            let coords = coords_in.map(|c| self.source(*c, g, &mut read)).transpose()?.flatten().zip(coords_in.map(offset));
            for (corners, idx) in polygons(prim, step) {
                let at = |k: usize, off: usize| idx.get(k * step + off).copied().unwrap_or(u32::MAX);
                for t in corners {
                    tris.push(t.map(|k| at(k, offset(vin))));
                    let vc = colors_src.as_ref().and_then(|(c, off)| average(&c.0, c.1, t.map(|k| at(k, *off))));
                    colors.push(vc.or(material));
                    uv.push(coords.as_ref().and_then(|(c, off)| place(&c.0, c.1, t.map(|k| at(k, *off)))).map(|p| (p, tex)));
                }
            }
        }
        self.b.add_textured(pos, tris, |i| colors[i], |i| uv[i])
    }
}

/// The triangles of a primitive as corner numbers, with the index list they refer to (`step`
/// indices per corner).
fn polygons(prim: Node, step: usize) -> Vec<(Vec<[usize; 3]>, Vec<u32>)> {
    let kind = prim.tag_name().name();
    let fan = |n: usize, first: usize| crate::model::polygon::fan(n).map(move |t| t.map(|i| first + i));
    // Read once for all the <p> (audit 27/11, D.6).
    let counts = if kind == "polylist" { tagged(prim, "vcount").next().map(ints).unwrap_or_default() } else { Vec::new() };
    tagged(prim, "p")
        .map(|p| {
            let idx = ints(p);
            let n = idx.len() / step;
            let tris: Vec<[usize; 3]> = match kind {
                "triangles" => (0..n / 3).map(|t| [t * 3, t * 3 + 1, t * 3 + 2]).collect(),
                "polylist" => {
                    let mut first = 0;
                    // Each polygon only over the corners that are there: the counts are the file's word.
                    counts.iter().flat_map(|&c| { let f = fan((c as usize).min(n.saturating_sub(first)), first); first = first.saturating_add(c as usize); f }).collect()
                }
                "tristrips" => crate::model::polygon::strip(n).collect(),
                // A polygon or a fan per <p>.
                _ => fan(n, 0).collect(),
            };
            (tris, idx)
        })
        .collect()
}

/// The corners on the picture (S, T with T upwards, as rows go down: turned).
fn place(c: &[f32], stride: usize, t: [u32; 3]) -> Option<[[f32; 2]; 3]> {
    let get = |i: u32| c.get(i as usize * stride..i as usize * stride + 2).map(|p| [p[0], 1.0 - p[1]]);
    Some([get(t[0])?, get(t[1])?, get(t[2])?])
}

fn average(c: &[f32], stride: usize, t: [u32; 3]) -> Option<[u8; 3]> {
    let get = |i: u32| c.get(i as usize * stride..i as usize * stride + 3);
    let (a, b, d) = (get(t[0])?, get(t[1])?, get(t[2])?);
    Some(std::array::from_fn(|k| ((a[k] + b[k] + d[k]) / 3.0 * 255.0).clamp(0.0, 255.0) as u8))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A Collada of one triangle whose primitives and materials are given.
    fn dae(primitives: &str, libraries: &str, bound: &str) -> String {
        format!(r##"<COLLADA>{libraries}<library_geometries><geometry id="g"><mesh>
          <source id="p"><float_array count="9">0 0 0 1 0 0 0 1 0</float_array><technique_common><accessor stride="3"/></technique_common></source>
          <vertices id="v"><input semantic="POSITION" source="#p"/></vertices>{primitives}</mesh></geometry></library_geometries>
          <library_visual_scenes><visual_scene id="s"><node><instance_geometry url="#g">{bound}</instance_geometry></node></visual_scene></library_visual_scenes>
          <scene><instance_visual_scene url="#s"/></scene></COLLADA>"##)
    }

    fn triangle(offset: u64) -> String {
        format!(r##"<triangles count="1"><input semantic="VERTEX" source="#v" offset="{offset}"/><p>0 1 2</p></triangles>"##)
    }

    /// Audit 30/12, C30.3: an `offset` as large as a number can be, one more than which is 0, was a
    /// division by zero: that primitive is left out, the others stay.
    #[test]
    fn an_offset_beyond_the_indices_is_left_out() {
        let read = |offsets: &[u64]| crate::model::parse(dae(&offsets.iter().map(|&o| triangle(o)).collect::<String>(), "", "").as_bytes(), "a.dae").map(|m| m.tris.len());
        assert_eq!(read(&[0]), Ok(1));
        for far in [u64::MAX, u64::MAX - 1, 1000] {
            assert_eq!(read(&[far]), Err(crate::occt_engine::no_surfaces()), "{far}");
            assert_eq!(read(&[far, 0]), Ok(1), "{far}");
        }
    }

    /// Audit 30/12, C30b.d2: the effect of each material was gone over without counting it: 100,000
    /// materials of one large effect, 12 MB, took a minute, and ten times as many hours. Scaled: 200
    /// materials of an effect of 2 KB under a cap of 100 triangles; within Collada's they open.
    #[test]
    fn the_effect_of_each_material_is_counted() {
        let effect = format!(r#"<library_effects><effect id="e"><!--{}--><diffuse><color>1 0 0 1</color></diffuse></effect></library_effects>"#, "made up ".repeat(256));
        let material = |i: usize| format!(r##"<material id="m{i}"><instance_effect url="#e"/></material>"##);
        let bound = |i: usize| format!(r##"<instance_material symbol="s{i}" target="#m{i}"/>"##);
        let all = |f: &dyn Fn(usize) -> String| (0..200).map(f).collect::<String>();
        let text = dae(&triangle(0), &format!("{effect}<library_materials>{}</library_materials>", all(&material)), &all(&bound));
        let read = |cap| super::read_up_to(text.as_bytes(), false, &|_| None, &Default::default(), cap).map(|m| m.tris.len());
        let r = read(crate::model_limit::Limit { max: 100, format: "collada" });
        assert!(r.as_ref().is_err_and(|e| e.starts_with(crate::model_limit::WORK)), "{r:?}");
        assert_eq!(read(crate::model_limit::COLLADA), Ok(1));
    }

    #[test]
    fn a_quad_moved_by_its_node_in_its_material() {
        let dae = r##"<COLLADA><asset><up_axis>Z_UP</up_axis></asset>
            <library_effects><effect id="e"><profile_COMMON><technique><lambert><diffuse><color>1 0 0 1</color></diffuse></lambert></technique></profile_COMMON></effect></library_effects>
            <library_materials><material id="m"><instance_effect url="#e"/></material></library_materials>
            <library_geometries><geometry id="g"><mesh>
              <source id="p"><float_array count="12">0 0 0 1 0 0 1 1 0 0 1 0</float_array><technique_common><accessor stride="3"/></technique_common></source>
              <vertices id="v"><input semantic="POSITION" source="#p"/></vertices>
              <polylist material="sym" count="1"><input semantic="VERTEX" source="#v" offset="0"/><vcount>4</vcount><p>0 1 2 3</p></polylist>
            </mesh></geometry></library_geometries>
            <library_visual_scenes><visual_scene id="s"><node><translate>5 0 0</translate>
              <instance_geometry url="#g"><bind_material><technique_common><instance_material symbol="sym" target="#m"/></technique_common></bind_material></instance_geometry>
            </node></visual_scene></library_visual_scenes>
            <scene><instance_visual_scene url="#s"/></scene></COLLADA>"##;
        let m = read(dae.as_bytes(), false, &|_| None, &Default::default()).unwrap();
        assert_eq!((m.tris.len(), m.colors[0], m.z_up), (2, [255, 0, 0], true));
        assert_eq!(m.pos[1], [6.0, 0.0, 0.0]);
        // The same quad with a picture: effect → sampler → surface → image → file next to it.
        let textured = dae
            .replace("<color>1 0 0 1</color>", r#"<texture texture="smp" texcoord="UV"/>"#)
            .replace("<profile_COMMON>", r#"<profile_COMMON><newparam sid="srf"><surface><init_from>img</init_from></surface></newparam><newparam sid="smp"><sampler2D><source>srf</source></sampler2D></newparam>"#)
            .replace("<library_effects>", r#"<library_images><image id="img"><init_from>./my%20pic.png</init_from></image></library_images><library_effects>"#)
            .replace(r#"<vertices id="v">"#, r#"<source id="t"><float_array>0 0 1 0 1 1 0 1</float_array><technique_common><accessor stride="2"/></technique_common></source><vertices id="v">"#)
            .replace(r##"<input semantic="VERTEX" source="#v" offset="0"/>"##, r##"<input semantic="VERTEX" source="#v" offset="0"/><input semantic="TEXCOORD" source="#t" offset="0"/>"##);
        let mut png = Vec::new();
        image::RgbaImage::new(2, 2).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let next = |name: &str| (name == "./my%20pic.png").then(|| png.clone());
        let m = read(textured.as_bytes(), false, &next, &Default::default()).unwrap();
        assert_eq!((m.tex.clone(), m.colors[0]), (vec![1, 1], [255; 3]));
        assert_eq!(m.uv[0][1], [1.0, 1.0]);
    }

    /// Audit 27/11, D.6: the cap of the visits counts the placements, not the work of each: a
    /// geometry whose positions are 8000 spaces, placed by 1000 nodes, had them read again at each
    /// one (8 million bytes for no point or triangle offered). Scaled: a cap of 100 triangles. A
    /// triangle placed 20 times opens within the same cap.
    #[test]
    fn audit_d6_work_of_each_instance_counted() {
        let cap = crate::model_limit::Limit { max: 100, format: "collada" };
        let dae = |numbers: &str, p: &str, n: usize| {
            let nodes = r##"<node><instance_geometry url="#g"/></node>"##.repeat(n);
            format!(r##"<COLLADA><library_geometries><geometry id="g"><mesh>
              <source id="p"><float_array>{numbers}</float_array><technique_common><accessor stride="3"/></technique_common></source>
              <vertices id="v"><input semantic="POSITION" source="#p"/></vertices>
              <triangles><input semantic="VERTEX" source="#v" offset="0"/><p>{p}</p></triangles>
            </mesh></geometry></library_geometries>
            <library_visual_scenes><visual_scene id="s">{nodes}</visual_scene></library_visual_scenes>
            <scene><instance_visual_scene url="#s"/></scene></COLLADA>"##)
        };
        let r = read_up_to(dae(&" ".repeat(8000), "", 1000).as_bytes(), false, &|_| None, &Default::default(), cap).map(|m| m.tris.len());
        assert!(r.as_ref().is_err_and(|e| e.starts_with("error-model-takes-too-long")), "{r:?}");
        let one = dae("0 0 0 1 0 0 0 1 0", "0 1 2", 20);
        assert_eq!(read_up_to(one.as_bytes(), false, &|_| None, &Default::default(), cap).map(|m| m.tris.len()), Ok(20));
    }

    /// Audit 27/11, D.6, the skin: a geometry of 2000 elements of nothing and a skin of no mesh,
    /// placed by 1000 nodes, was searched for its skin at each one (2 million nodes). Scaled as
    /// above.
    #[test]
    fn audit_d6_work_of_each_skin_counted() {
        let cap = crate::model_limit::Limit { max: 100, format: "collada" };
        let nodes = r##"<node><instance_geometry url="#g"/></node>"##.repeat(1000);
        let dae = format!(r##"<COLLADA><library_geometries><geometry id="g">{}<skin source="#none"/></geometry></library_geometries>
            <library_visual_scenes><visual_scene id="s">{nodes}</visual_scene></library_visual_scenes>
            <scene><instance_visual_scene url="#s"/></scene></COLLADA>"##, "<a/>".repeat(2000));
        let r = read_up_to(dae.as_bytes(), false, &|_| None, &Default::default(), cap).map(|m| m.tris.len());
        assert!(r.as_ref().is_err_and(|e| e.starts_with("error-model-takes-too-long")), "{r:?}");
    }

    /// Audit 6.6: a chain of 60 nodes, each one instancing the next twice, the last one empty:
    /// 2^60 visits in a file of a few KB (a node instancing itself is stopped at once by the
    /// depth; a chain is not). It must end (refused, or found empty) without visiting them all.
    /// `AUDIT_N` = fewer levels, to measure how the time grows. Run alone, with a time limit.
    #[test]
    fn audit_6_6_dae_node() {
        let levels: u32 = std::env::var("AUDIT_N").ok().and_then(|v| v.parse().ok()).unwrap_or(60);
        let twice = |k: u32| if k < levels { format!(r##"<instance_node url="#n{k}"/>"##).repeat(2) } else { String::new() };
        let library: String = (1..levels).map(|k| format!(r#"<node id="n{k}">{}</node>"#, twice(k + 1))).collect();
        let dae = format!(r#"<COLLADA><library_nodes>{library}</library_nodes><library_visual_scenes><visual_scene><node id="n0">{}</node></visual_scene></library_visual_scenes></COLLADA>"#, twice(1));
        println!("DAE of {} bytes, 2^{} visits", dae.len(), levels - 1);
        let t = std::time::Instant::now();
        let r = crate::model::parse(dae.as_bytes(), "a.dae");
        println!("ended in {:.2?}: {:?}", t.elapsed(), r.as_ref().map(|m| m.tris.len()));
        assert!(r.is_err());
    }

    /// Audit 6.6: a polylist of one real triangle and a thousand polygons that say they have
    /// 4 294 967 295 corners each (a number that cannot be read counts as that too): the fan of
    /// each one is walked corner by corner, 4 thousand million turns per number, to find that no
    /// triangle is inside the three indices of `<p>`. It must end, with the triangle or refused.
    /// `AUDIT_N` = a smaller number of corners, to measure how the time grows. Run alone, with a
    /// time limit.
    #[test]
    fn audit_6_6_dae_polylist() {
        let corners: u64 = std::env::var("AUDIT_N").ok().and_then(|v| v.parse().ok()).unwrap_or(u32::MAX as u64);
        let vcount = format!("3{}", format!(" {corners}").repeat(1000));
        let dae = format!(
            r##"<COLLADA><library_geometries><geometry id="g"><mesh><source id="p"><float_array>0 0 0 1 0 0 0 1 0</float_array></source><vertices id="v"><input semantic="POSITION" source="#p"/></vertices><polylist><input semantic="VERTEX" source="#v"/><vcount>{vcount}</vcount><p>0 1 2</p></polylist></mesh></geometry></library_geometries></COLLADA>"##
        );
        println!("DAE of {} bytes, 1000 polygons of {corners} corners", dae.len());
        let t = std::time::Instant::now();
        let r = crate::model::parse(dae.as_bytes(), "a.dae");
        println!("ended in {:.2?}: {:?}", t.elapsed(), r.as_ref().map(|m| m.tris.len()));
        assert_eq!(r.map(|m| m.tris.len()), Ok(1));
    }
}
