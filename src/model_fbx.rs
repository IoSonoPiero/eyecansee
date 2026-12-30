//! FBX (Autodesk: Maya, 3ds Max, Blender, game engines), binary and text, through `ufbx` (C,
//! MIT or public domain): every visible mesh in the place of its node, in the colour of the
//! material of each face or of its vertex colours, with its picture (in the file or next to it),
//! its roughness, metal, bumps, occlusion and glow, and the vertices' normals, with Y up.

use crate::model::{Builder, Mesh, Sibling, Surface};

pub fn read(bytes: &[u8], sibling: Sibling) -> Result<Mesh, String> {
    let limit = memory_limit(bytes.len());
    let allocator = || ufbx::AllocatorOpts { memory_limit: limit, ..Default::default() };
    let opts = ufbx::LoadOpts {
        target_axes: ufbx::CoordinateAxes::right_handed_y_up(),
        ignore_animation: true,
        temp_allocator: allocator(),
        result_allocator: allocator(),
        ..Default::default()
    };
    let scene = ufbx::load_memory(bytes, opts).map_err(|e| match e.type_ {
        ufbx::ErrorType::MemoryLimit => crate::model_limit::too_many(crate::model_limit::MEMORY, limit),
        _ => e.description.to_string(),
    })?;
    let mut b = Builder::up_to(crate::model_limit::FBX);
    let mut idx = Vec::new();
    // Picture and surface of each material, made once.
    let mut looks: std::collections::HashMap<u32, (u16, u16)> = std::collections::HashMap::new();
    for node in scene.nodes.iter().filter(|n| n.visible) {
        let Some(mesh) = node.mesh.as_ref() else { continue };
        let m = &node.geometry_to_world;
        let pos: Vec<[f32; 3]> = mesh.vertex_position.indices.iter().map(|&i| {
            let p = ufbx::transform_position(m, mesh.vertex_position.values[i as usize]);
            [p.x as f32, p.y as f32, p.z as f32]
        }).collect();
        let materials = if node.materials.is_empty() { &mesh.materials } else { &node.materials };
        let (mut tris, mut colors, mut shine) = (Vec::new(), Vec::new(), Vec::new());
        for (f, face) in mesh.faces.iter().enumerate() {
            let n = ufbx::triangulate_face_vec(&mut idx, mesh, *face) as usize;
            let mat = mesh.face_material.get(f).and_then(|&i| materials.get(i as usize));
            let (tex, surface) = mat.map_or((0, 0), |m| {
                *looks.entry(m.element.element_id).or_insert_with(|| {
                    let tex = picture(&mut b, [&m.pbr.base_color, &m.fbx.diffuse_color], sibling);
                    let s = surface(&mut b, m, sibling);
                    (tex, b.surface(s))
                })
            });
            for t in idx.as_chunks::<3>().0.iter().take(n) {
                tris.push(*t);
                let corners = (tex > 0 || surface > 0).then(|| corners(mesh, t)).flatten();
                shine.push((corners.map(|c| (c, tex)), surface, normals(mesh, &node.geometry_to_world, t)));
                // The picture alone, as 3D programs show it.
                let base = if tex > 0 && corners.is_some() { Some([255; 3]) } else { mat.and_then(|m| color(m)) };
                // Vertex colours tint the material's, as 3D programs show them.
                colors.push(match (base, vertex_color(mesh, t)) {
                    (Some(m), Some(v)) => Some(std::array::from_fn(|k| (m[k] as u16 * v[k] as u16 / 255) as u8)),
                    (m, v) => v.or(m),
                });
            }
        }
        b.add_shiny(pos, tris, |i| colors[i], |i| shine[i])?;
    }
    b.finish(false)
}

/// What each of ufbx's two allocators (the scene, and its work while reading) may hold for a file
/// of `len` bytes: half of what the file may unpack to (`model_3mf::may_unpack`), as ufbx unpacks
/// the arrays packed with DEFLATE before `Builder` sees a triangle, and allocates an array's
/// declared size before unpacking it (DS1, audit of 27/11). The real FBX files held at most 29
/// times their size, those over 1 MB at most 3 times (`fbx_memory_live`, 3/12/2026).
fn memory_limit(len: usize) -> usize {
    usize::try_from(crate::model_3mf::may_unpack(len as u64) / 2).unwrap_or(usize::MAX)
}

/// How the material takes the light. A picture of roughness or metal takes the place of its value.
fn surface(b: &mut Builder, m: &ufbx::Material, sibling: Sibling) -> Surface {
    let value = |c: &ufbx::MaterialMap, default: f32| if c.texture.is_some() { 1.0 } else if c.has_value { c.value_vec4.x as f32 } else { default };
    let glow = if m.pbr.emission_color.has_value { rgb(m.pbr.emission_color.value_vec4).map(|v| v as f32 / 255.0 * value(&m.pbr.emission_factor, 1.0)) } else { [0.0; 3] };
    Surface {
        metallic: value(&m.pbr.metalness, 0.0).clamp(0.0, 1.0),
        roughness: value(&m.pbr.roughness, 1.0).clamp(0.0, 1.0),
        occlusion: if m.pbr.ambient_occlusion.texture.is_some() { 1.0 } else { 0.0 },
        glow: glow.map(|v| v.clamp(0.0, 1.0)),
        bumps: picture(b, [&m.pbr.normal_map, &m.fbx.normal_map], sibling),
        rough_metal: rough_metal(b, m, sibling),
        occlusion_map: picture(b, [&m.pbr.ambient_occlusion, &m.pbr.ambient_occlusion], sibling),
        glow_map: picture(b, [&m.pbr.emission_color, &m.fbx.emission_color], sibling),
    }
}

/// The corners' normals, turned with the node.
fn normals(mesh: &ufbx::Mesh, m: &ufbx::Matrix, t: &[u32; 3]) -> Option<[[f32; 3]; 3]> {
    let vn = &mesh.vertex_normal;
    if !vn.exists {
        return None;
    }
    let c = t.map(|i| vn.indices.get(i as usize).and_then(|&k| vn.values.get(k as usize)).map(|&n| ufbx::transform_direction(m, n)).map(|n| [n.x as f32, n.y as f32, n.z as f32]));
    c.iter().all(Option::is_some).then(|| c.map(Option::unwrap_or_default))
}

/// The picture of the first of `maps` that has one: in the FBX file, or the file it names.
fn picture(b: &mut Builder, maps: [&ufbx::MaterialMap; 2], sibling: Sibling) -> u16 {
    let Some(file) = maps.into_iter().find_map(file) else { return 0 };
    b.texture_file(name(file), &|n| if file.content.is_empty() { sibling(n) } else { Some(file.content.to_vec()) })
}

/// The picture file of a map; of layered and procedural textures, their first.
fn file(map: &ufbx::MaterialMap) -> Option<&ufbx::Texture> {
    let t = map.texture.as_ref()?;
    if t.type_ == ufbx::TextureType::File { Some(t) } else { t.file_textures.first().map(|f| &**f) }
}

fn name(file: &ufbx::Texture) -> &str {
    if file.relative_filename.is_empty() { &file.filename } else { &file.relative_filename }
}

/// Roughness and metal, two grey pictures in FBX, as one picture the way glTF has them (green
/// and blue): what the renderers read.
fn rough_metal(b: &mut Builder, m: &ufbx::Material, sibling: Sibling) -> u16 {
    let mut grey = |map: &ufbx::MaterialMap| {
        let f = file(map)?;
        let n = name(f);
        let bytes = if f.content.is_empty() { sibling(n).or_else(|| sibling(n.rsplit(['/', '\\']).next()?)) } else { Some(f.content.to_vec()) };
        grey_of(b, &bytes?)
    };
    let (rough, metal) = (grey(&m.pbr.roughness), grey(&m.pbr.metalness));
    combined(rough.as_ref(), metal.as_ref()).map_or(0, |img| b.texture(img))
}

/// A picture in grey, from its bytes (`model::picture`).
fn grey_of(b: &mut Builder, bytes: &[u8]) -> Option<image::GrayImage> {
    let (img, cut) = crate::model::picture(bytes)?;
    b.note_cut(cut);
    (img.width() > 0).then(|| img.into_luma8())
}

/// Roughness in green, metal in blue, at the size of the larger; white where one is missing.
fn combined(rough: Option<&image::GrayImage>, metal: Option<&image::GrayImage>) -> Option<image::RgbaImage> {
    let (w, h) = [rough, metal].into_iter().flatten().map(|i| i.dimensions()).max_by_key(|&(w, h)| w as u64 * h as u64)?;
    let at = |i: Option<&image::GrayImage>, x: u32, y: u32| i.map_or(255, |i| i.get_pixel(x * i.width() / w, y * i.height() / h)[0]);
    Some(image::RgbaImage::from_fn(w, h, |x, y| image::Rgba([0, at(rough, x, y), at(metal, x, y), 255])))
}

/// Where the triangle's corners lie on the picture (V downwards, as the picture's rows).
fn corners(mesh: &ufbx::Mesh, t: &[u32; 3]) -> Option<[[f32; 2]; 3]> {
    let uv = &mesh.vertex_uv;
    if !uv.exists {
        return None;
    }
    let c = t.map(|i| uv.indices.get(i as usize).and_then(|&k| uv.values.get(k as usize)).map(|p| [p.x as f32, 1.0 - p.y as f32]));
    c.iter().all(Option::is_some).then(|| c.map(Option::unwrap_or_default))
}

fn rgb(c: ufbx::Vec4) -> [u8; 3] {
    [c.x, c.y, c.z].map(|v| (v.clamp(0.0, 1.0) * 255.0) as u8)
}

/// The base colour of PBR materials, otherwise the classic diffuse colour.
fn color(m: &ufbx::Material) -> Option<[u8; 3]> {
    [&m.pbr.base_color, &m.fbx.diffuse_color].into_iter().find(|c| c.has_value).map(|c| rgb(c.value_vec4))
}

/// The average of the triangle's corners, the indices being of `vertex_indices` (corners).
fn vertex_color(mesh: &ufbx::Mesh, t: &[u32; 3]) -> Option<[u8; 3]> {
    let vc = &mesh.vertex_color;
    if !vc.exists {
        return None;
    }
    let c: Vec<ufbx::Vec4> = t.iter().filter_map(|&i| vc.indices.get(i as usize).and_then(|&k| vc.values.get(k as usize)).copied()).collect();
    (c.len() == 3).then(|| rgb(ufbx::Vec4 { x: (c[0].x + c[1].x + c[2].x) / 3.0, y: (c[0].y + c[1].y + c[2].y) / 3.0, z: (c[0].z + c[1].z + c[2].z) / 3.0, w: 1.0 }))
}

#[cfg(test)]
mod tests {
    #[test]
    fn roughness_and_metal_in_one_picture() {
        let rough = image::GrayImage::from_pixel(4, 4, image::Luma([10]));
        let metal = image::GrayImage::from_pixel(2, 2, image::Luma([200]));
        let c = super::combined(Some(&rough), Some(&metal)).unwrap();
        assert_eq!((c.dimensions(), c.get_pixel(3, 3).0), ((4, 4), [0, 10, 200, 255]));
        assert_eq!(super::combined(None, Some(&metal)).unwrap().get_pixel(0, 0).0, [0, 255, 200, 255]);
        assert!(super::combined(None, None).is_none());
    }

    /// Audit 30/12, N56.1: a large picture of roughness or metal is made smaller before the two are
    /// put together, four bytes a pixel at the size of the larger.
    #[test]
    fn a_large_grey_picture_is_made_smaller_first() {
        let png = crate::model::tests::grey_png(4096, 4096);
        let (img, peak) = crate::test_alloc::peak(|| super::combined(super::grey_of(&mut Default::default(), &png).as_ref(), None).unwrap());
        assert_eq!(img.dimensions(), (2048, 2048));
        assert!(peak < 48 << 20, "{peak} bytes held");
    }

    #[test]
    fn not_fbx_refused() {
        assert!(super::read(b"not an fbx file at all", &|_| None).is_err());
    }

    /// What writes a node inside another.
    type Inside<'a> = &'a dyn Fn(&mut Vec<u8>);

    /// A node of a binary FBX 7.4: its properties already written, and the nodes inside it.
    fn node(out: &mut Vec<u8>, name: &str, props: &[Vec<u8>], inside: &[Inside]) {
        let start = out.len();
        out.extend([0; 4]);
        out.extend((props.len() as u32).to_le_bytes());
        out.extend((props.iter().map(Vec::len).sum::<usize>() as u32).to_le_bytes());
        out.push(name.len() as u8);
        out.extend(name.as_bytes());
        props.iter().for_each(|p| out.extend(p));
        if !inside.is_empty() {
            inside.iter().for_each(|f| f(out));
            out.extend([0; 13]);
        }
        let end = (out.len() as u32).to_le_bytes();
        out[start..start + 4].copy_from_slice(&end);
    }

    fn string(s: &[u8]) -> Vec<u8> {
        [&b"S"[..], &(s.len() as u32).to_le_bytes(), s].concat()
    }

    fn long(v: i64) -> Vec<u8> {
        [&b"L"[..], &v.to_le_bytes()].concat()
    }

    /// An array property of `kind` (`d`, `i`), its `count` elements packed with DEFLATE (zlib).
    fn packed(kind: u8, count: u32, raw: &[u8]) -> Vec<u8> {
        use std::io::Write;
        let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::best());
        z.write_all(raw).unwrap();
        let z = z.finish().unwrap();
        [&[kind][..], &count.to_le_bytes(), &1u32.to_le_bytes(), &(z.len() as u32).to_le_bytes(), &z].concat()
    }

    /// A binary FBX of one triangle whose vertices are `count` points, all at 0, packed: small on
    /// the disk, `count` × 24 bytes once unpacked.
    fn fbx_of_points(count: u32) -> Vec<u8> {
        let mut out = b"Kaydara FBX Binary  \0\x1a\0".to_vec();
        out.extend(7400u32.to_le_bytes());
        let zeros = vec![0u8; count as usize * 24];
        let corners: Vec<u8> = [0i32, 1, -3].iter().flat_map(|i| i.to_le_bytes()).collect();
        node(&mut out, "Objects", &[], &[
            &|o| node(o, "Geometry", &[long(1), string(b"Tri\0\x01Geometry"), string(b"Mesh")], &[
                &|o| node(o, "Vertices", &[packed(b'd', count * 3, &zeros)], &[]),
                &|o| node(o, "PolygonVertexIndex", &[packed(b'i', 3, &corners)], &[]),
            ]),
            &|o| node(o, "Model", &[long(2), string(b"Tri\0\x01Model"), string(b"Mesh")], &[]),
        ]);
        node(&mut out, "Connections", &[], &[
            &|o| node(o, "C", &[string(b"OO"), long(1), long(2)], &[]),
            &|o| node(o, "C", &[string(b"OO"), long(2), long(0)], &[]),
        ]);
        out.extend([0; 13]);
        out.extend([0; 160]);
        out
    }

    /// The synthetic file is a true FBX: a triangle of three points.
    #[test]
    fn small_synthetic_fbx_opens() {
        let m = super::read(&fbx_of_points(3), &|_| None).unwrap();
        assert_eq!(m.tris.len(), 1);
    }

    /// DS1 (audit of 27/11): the arrays of a binary FBX packed with DEFLATE are unpacked by ufbx
    /// (C, through Rust's allocator, so counted here) before `Builder` sees a triangle. A file of
    /// some 100 KB whose points unpack to 96 MB, a thousand times its size, is refused with the
    /// memory's message before ufbx asks for them.
    #[test]
    fn packed_fbx_refused_before_unpacking() {
        let points = 4_000_000;
        let bytes = fbx_of_points(points);
        assert!(points as u64 * 24 >= 4 * crate::model_3mf::may_unpack(bytes.len() as u64), "{} bytes", bytes.len());
        let (r, peak) = crate::test_alloc::peak(|| super::read(&bytes, &|_| None).map(|m| m.tris.len()));
        assert!(r.as_ref().is_err_and(|e| e.starts_with(crate::model_limit::MEMORY)) && peak < 8 << 20, "{r:?}, {peak} bytes held for a file of {} bytes", bytes.len());
    }

    /// What ufbx holds at most reading each FBX named in `EYECANSEE_FBX_FILES` (paths apart by
    /// `:`), against the file's size and its triangles: `cargo test fbx_memory_live -- --ignored
    /// --nocapture`.
    #[test]
    #[ignore = "models of your own: EYECANSEE_FBX_FILES"]
    fn fbx_memory_live() {
        for path in std::env::var("EYECANSEE_FBX_FILES").expect("EYECANSEE_FBX_FILES").split(':').filter(|p| !p.is_empty()) {
            let bytes = std::fs::read(path).unwrap();
            let opts = || ufbx::LoadOpts { target_axes: ufbx::CoordinateAxes::right_handed_y_up(), ignore_animation: true, ..Default::default() };
            let (scene, peak) = crate::test_alloc::peak(|| ufbx::load_memory(&bytes, opts()).ok());
            let (tris, result, temp) = scene.as_ref().map_or((0, 0, 0), |s| (s.meshes.iter().map(|m| m.num_triangles).sum::<usize>(), s.metadata.result_memory_used, s.metadata.temp_memory_used));
            drop(scene);
            let read = super::read(&bytes, &|_| None).map(|m| m.tris.len());
            println!("FBX {path}: {} bytes, ufbx peak {peak} ({:.1} times), result {result}, temp {temp}, {tris} triangles, read {read:?}", bytes.len(), peak as f64 / bytes.len() as f64);
        }
    }
}
