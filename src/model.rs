//! 3D models made of triangles, read into one `Mesh` that `render3d` draws: in the grid, in the
//! viewer and in screenshots. STL and OBJ here, the other formats of `MODEL` each in its own
//! `model_*` file (`read_as`), STEP, IGES and BREP through the CAD engine (`occt`).

use std::io::Cursor;

pub(crate) mod polygon;
pub(crate) mod vec3;

/// Extensions read as 3D models.
pub(crate) const MODEL: &[&str] = &["stl", "obj", "ply", "glb", "gltf", "3mf", "ifc", "fbx", "3ds", "off", "amf", "dae", "zae", "wrl", "wrz", "x3d", "x3dv", "x3dz", "x3dvz"];

/// Beyond this the file is refused instead of filling the memory, in the formats without a cap
/// of their own (`model_limit`): the drawings of the CAD engine (STEP, IGES, BREP), which take 525
/// to 2385 bytes and 6 to 45 µs a triangle (D1s, measured 4/12/2026), so 5 million stay under 8 GB.
pub(crate) const MAX_TRIANGLES: usize = 5_000_000;
/// Nodes, instances and blocks placed while reading one model or drawing (`Builder::visit`,
/// `cad::Walk::block`). A part can be placed by many parents, each placed by many more: a file of
/// a few KB can ask for 10^32 placements. A million is far more than a scene places (a 3MF plate
/// places hundreds); an AMF reaches it in 3 s in a debug build.
pub(crate) const MAX_VISITS: usize = 1_000_000;
/// What reading the parts placed may go over, in times `Limit::offered` (`Builder::work`): bytes
/// of XML, or numbers and fields in X3D and VRML. A part placed a million times was read a
/// million times, though it brought nothing (audit 27/11, D.6). The real files of the collection
/// go over up to 330 bytes a triangle (AMF; 3MF 125, Collada 200), so some 220 a point or
/// triangle offered: a part placed again and again up to the offered cap stays within 256 times.
/// The most of them takes 0.9 times the offered cap (`audit_d6_work_live`, 28/11/2026). At the
/// cap, 10 to 20 GB gone over: at a few GB a second, seconds instead of hours (not measured).
pub(crate) const WORK_TIMES: usize = 256;
/// Normals are worked out (`model_smooth`) up to this many triangles: 36 bytes each.
const SMOOTH_MAX: usize = 20_000_000;

/// Also STEP, IGES and BREP (`occt`), read by the CAD engine.
pub fn is_model(name: &str) -> bool {
    ext(name).is_some_and(|e| MODEL.contains(&e.as_str())) || crate::occt::is_occt(name)
}

fn ext(name: &str) -> Option<String> {
    Some(name.rsplit_once('.')?.1.to_lowercase())
}

/// Triangles in one list, with the box around them for the camera.
#[derive(Debug)]
pub struct Mesh {
    pub pos: Vec<[f32; 3]>,
    /// Every index is within `pos` and on a finite point: `Builder` drops the other triangles
    /// (`add_shiny`, `finish`), and a `Mesh` is made only there, so the renderers, the exports and
    /// the measures index `pos` without checking (audit 4.15 e, `triangles_point_inside`).
    pub tris: Vec<[u32; 3]>,
    /// One per triangle, or empty: all in the default colour.
    pub colors: Vec<[u8; 3]>,
    /// Z points up (3D printing, CAD: STL, 3MF), otherwise Y (glTF, OBJ, scans in PLY).
    pub z_up: bool,
    pub center: [f32; 3],
    pub radius: f32,
    /// Half the size of its box along X, Y and Z: how far a section's plane goes from the centre.
    pub half: [f32; 3],
    /// Per triangle, or empty without textures: where its corners are on its picture (u to the
    /// right, v down from the top, repeating outside 0-1), and which picture (0 = none, else
    /// the index in `textures` plus one).
    pub uv: Vec<[[f32; 2]; 3]>,
    pub tex: Vec<u16>,
    pub textures: Vec<std::sync::Arc<image::RgbaImage>>,
    /// Per triangle, or empty when no triangle has one: its surface (0 = matte, as without; else
    /// the index in `surfaces` plus one) and its corners' normals (zero: the face's own).
    pub surface: Vec<u16>,
    pub surfaces: Vec<Surface>,
    pub normals: Vec<[[f32; 3]; 3]>,
    /// The unit of its coordinates when the format or the file says it (`unit_of`), for the
    /// measures; `None` for the formats without one (STL, OBJ, PLY…).
    pub unit: Option<&'static str>,
    /// What was read differently from the file, for the viewer's status bar: Fluent ids, each once
    /// (`Builder::warn`).
    pub warnings: Vec<&'static str>,
    /// Pictures not kept as the file has them: read smaller (`model_export::LOST_SMALLER`) or left
    /// out beyond `MAX_TEXTURES` (`LOST_LEFT_OUT`); said at the end of an export (#340).
    pub pictures_cut: Vec<&'static str>,
    /// Points or lines drawn as small solids (a point cloud, `model_lines`), and so exported.
    pub solids: bool,
}

/// How a surface takes the light beyond its colour, as glTF describes it (metallic-roughness).
/// The renderers light it the same way (`render3d::shade`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Surface {
    pub metallic: f32,
    pub roughness: f32,
    /// How much of the occlusion picture darkens the ambient light (0 = none).
    pub occlusion: f32,
    /// Light of its own, added to the lit colour (sRGB values, 0-1).
    pub glow: [f32; 3],
    /// Pictures (`Builder::texture`, 0 = none) on the triangle's texture coordinates: bumps as a
    /// normal map, roughness (green) and metal (blue), occlusion (red), glow.
    pub bumps: u16,
    pub rough_metal: u16,
    pub occlusion_map: u16,
    pub glow_map: u16,
}

impl Default for Surface {
    fn default() -> Self {
        Surface { metallic: 0.0, roughness: 1.0, occlusion: 0.0, glow: [0.0; 3], bumps: 0, rough_metal: 0, occlusion_map: 0, glow_map: 0 }
    }
}

/// Pictures in one model, and their long side: enough for the screen, not too much memory.
pub(crate) const MAX_TEXTURES: usize = 64;
pub(crate) const TEXTURE_SIDE: u32 = 2048;
/// The longest side a picture of a material may have in its file: the largest graphics cards take.
const PICTURE_SIDE: u32 = 16_384;

/// A picture of a material as read (`picture`), and what of it was not kept (`Mesh::pictures_cut`).
pub(crate) type Picture = (image::DynamicImage, Option<&'static str>);

/// The picture of a material in `bytes`, made smaller beyond `TEXTURE_SIDE` with its pixels as they
/// are in the file, before they become RGBA: one in grey, at the most the library decodes, took five
/// times as much (audit 30/12, N56.1). One beyond that, or `PICTURE_SIDE`, is empty, left out.
pub(crate) fn picture(bytes: &[u8]) -> Option<Picture> {
    use crate::model_export::{LOST_LEFT_OUT, LOST_SMALLER};
    let mut reader = image::ImageReader::new(Cursor::new(bytes)).with_guessed_format().ok()?;
    let mut limits = image::Limits::default();
    (limits.max_image_width, limits.max_image_height) = (Some(PICTURE_SIDE), Some(PICTURE_SIDE));
    reader.limits(limits);
    let format = reader.format();
    let img = match reader.decode() {
        Ok(img) => crate::decode::light::of(crate::decode::tiff_alpha::apart(img, bytes), format),
        Err(image::ImageError::Limits(_)) => return Some((image::DynamicImage::new_rgba8(0, 0), Some(LOST_LEFT_OUT))),
        Err(_) => return None,
    };
    let (w, h) = (img.width(), img.height());
    let long = w.max(h);
    if long <= TEXTURE_SIDE {
        return Some((img, None));
    }
    Some((img.thumbnail_exact((w * TEXTURE_SIDE / long).max(1), (h * TEXTURE_SIDE / long).max(1)), Some(LOST_SMALLER)))
}

/// A triangle's texture: its corners on the picture and which picture (`Builder::texture`).
pub(crate) type Textured = ([[f32; 2]; 3], u16);

/// What a triangle has beyond its colour: its texture (the picture may be 0 when only the surface
/// has pictures), its surface (`Builder::surface`, 0 = matte) and its corners' normals.
pub(crate) type Shine = (Option<Textured>, u16, Option<[[f32; 3]; 3]>);

#[cfg(test)]
thread_local! {
    /// The work and the offered cap of the last model finished on this thread (`Builder::work`).
    pub(crate) static WORK_DONE: std::cell::Cell<(usize, usize)> = const { std::cell::Cell::new((0, 0)) };
}

/// Collects the parts of a model (glTF primitives, OBJ groups, 3MF objects) into one mesh.
#[derive(Default)]
pub(crate) struct Builder {
    pos: Vec<[f32; 3]>,
    tris: Vec<[u32; 3]>,
    /// Per triangle, from the first triangle that has one; shorter (or empty) when the last ones
    /// have none: a scan of 28 million triangles does not take 80 bytes for each of them (#191).
    colors: Vec<Option<[u8; 3]>>,
    uv: Vec<Option<Textured>>,
    textures: Vec<std::sync::Arc<image::RgbaImage>>,
    /// Pictures already read by `texture_file`, by the name the model gives them.
    named: std::collections::HashMap<String, u16>,
    surfaces: Vec<Surface>,
    /// The number of each of `surfaces`, by its numbers' bits and its pictures: looked for at each
    /// part placed, one after the other it took minutes (audit 30/12, C30b.d3).
    surface_of: std::collections::HashMap<([u32; 6], [u16; 4]), u16>,
    /// Per triangle, as `colors`: surface and normals (`Shine`).
    shine: Vec<(u16, Option<[[f32; 3]; 3]>)>,
    /// Nodes and instances placed so far (`visit`), points and triangles brought (`Limit::offered`).
    visits: usize,
    offered: usize,
    /// What the parts placed so far were gone over for (`work`).
    work: usize,
    warnings: Vec<&'static str>,
    /// What of the pictures was not kept as the file has it (`Mesh::pictures_cut`).
    cut: Vec<&'static str>,
    solids: bool,
    /// The cap of the format read (`model_limit`).
    limit: crate::model_limit::Limit,
}

impl Builder {
    /// For a format with a cap of its own (`model_limit`); `default` has the others'.
    pub(crate) fn up_to(limit: crate::model_limit::Limit) -> Self {
        Builder { limit, ..Default::default() }
    }

    pub(crate) fn limit(&self) -> crate::model_limit::Limit {
        self.limit
    }

    /// Something read differently from the file, said once in the viewer (`Mesh::warnings`).
    pub(crate) fn warn(&mut self, id: &'static str) {
        if !self.warnings.contains(&id) {
            self.warnings.push(id);
        }
    }

    /// Adds a part; its triangles index its own `pos`. Triangles outside `pos` are dropped
    /// (files are not trusted). `colors`: one per triangle, or `None` for the default.
    pub(crate) fn add(&mut self, pos: Vec<[f32; 3]>, tris: impl IntoIterator<Item = [u32; 3]>, color: impl FnMut(usize) -> Option<[u8; 3]>) -> Result<(), String> {
        self.add_textured(pos, tris, color, |_| None)
    }

    /// As `add`, with the texture of each triangle (`None` for none).
    pub(crate) fn add_textured(&mut self, pos: Vec<[f32; 3]>, tris: impl IntoIterator<Item = [u32; 3]>, color: impl FnMut(usize) -> Option<[u8; 3]>, mut uv: impl FnMut(usize) -> Option<Textured>) -> Result<(), String> {
        self.add_shiny(pos, tris, color, |i| (uv(i), 0, None))
    }

    /// As `add`, with texture, surface and normals of each triangle.
    pub(crate) fn add_shiny(&mut self, pos: Vec<[f32; 3]>, tris: impl IntoIterator<Item = [u32; 3]>, mut color: impl FnMut(usize) -> Option<[u8; 3]>, mut shine: impl FnMut(usize) -> Shine) -> Result<(), String> {
        let offered = self.limit.offered();
        self.offered = self.offered.saturating_add(pos.len());
        if self.offered > offered {
            return Err(crate::model_limit::too_many(crate::model_limit::OFFERED, offered));
        }
        let base = self.pos.len() as u32;
        let n = pos.len() as u32;
        let tris = tris.into_iter();
        // As many as given at once (a list), not twice as many by growing.
        self.tris.reserve(tris.size_hint().0.min(self.limit.max + 1));
        for (i, t) in tris.enumerate() {
            if t.iter().all(|&v| v < n) {
                self.tris.push(t.map(|v| v + base));
                let (uv, surface, normals) = shine(i);
                let uv = uv.filter(|(c, k)| (*k > 0 || surface > 0) && c.iter().flatten().all(|v| v.is_finite()));
                let normals = normals.filter(|n| n.iter().flatten().all(|v| v.is_finite()));
                let k = self.tris.len() - 1;
                pad(&mut self.colors, k, color(i));
                pad(&mut self.uv, k, uv);
                pad(&mut self.shine, k, (surface, normals));
            }
            self.offered += 1;
            self.limit.check(self.tris.len())?;
            if self.offered > offered {
                return Err(crate::model_limit::too_many(crate::model_limit::OFFERED, offered));
            }
        }
        self.pos.extend(pos);
        Ok(())
    }

    /// One more node or instance placed, counted before walking into it (`MAX_VISITS`).
    pub(crate) fn visit(&mut self) -> Result<(), String> {
        self.visits += 1;
        if self.visits > MAX_VISITS {
            return Err(crate::model_limit::too_many(crate::model_limit::PLACED, MAX_VISITS));
        }
        Ok(())
    }

    /// `n` more bytes of a part's XML (or numbers and fields of a part in X3D) gone over at a
    /// placement, refused beyond `WORK_TIMES` × `Limit::offered`.
    pub(crate) fn work(&mut self, n: usize) -> Result<(), String> {
        self.work = self.work.saturating_add(n);
        let most = WORK_TIMES.saturating_mul(self.limit.offered());
        if self.work > most {
            return Err(crate::model_limit::too_many(crate::model_limit::WORK, most));
        }
        Ok(())
    }

    /// What follows are points or lines drawn as small solids (`Mesh::solids`).
    pub(crate) fn made_solid(&mut self) {
        self.solids = true;
    }

    /// How many more pictures the model keeps (`MAX_TEXTURES`).
    pub(crate) fn pictures_room(&self) -> usize {
        MAX_TEXTURES.saturating_sub(self.textures.len())
    }

    /// What of a picture was not kept, said once (`Mesh::pictures_cut`).
    pub(crate) fn note_cut(&mut self, cut: Option<&'static str>) {
        self.cut.extend(cut.filter(|id| !self.cut.contains(id)));
    }

    /// `texture` of a picture as `picture` read it.
    pub(crate) fn keep(&mut self, (img, cut): Picture) -> u16 {
        self.note_cut(cut);
        self.texture(img.into_rgba8())
    }

    /// A picture for the triangles that follow, within `TEXTURE_SIDE` (`picture`): its number
    /// for `add_textured`, or 0 when the model has too many already.
    pub(crate) fn texture(&mut self, img: image::RgbaImage) -> u16 {
        if self.textures.len() >= MAX_TEXTURES || img.width() == 0 || img.height() == 0 {
            self.note_cut((self.textures.len() >= MAX_TEXTURES).then_some(crate::model_export::LOST_LEFT_OUT));
            return 0;
        }
        self.textures.push(std::sync::Arc::new(img));
        self.textures.len() as u16
    }

    /// A surface for the triangles that follow: its number for `add_shiny`, the same for the same.
    /// Its numbers within 0 to 1, whatever the file says (audit 30/12, N56.4: one beyond what a
    /// number can hold was written "inf" in a GLB).
    pub(crate) fn surface(&mut self, s: Surface) -> u16 {
        // + 0.0: a -0 as a 0.
        let within = |v: f32| if v.is_nan() { 0.0 } else { v.clamp(0.0, 1.0) + 0.0 };
        let s = Surface { metallic: within(s.metallic), roughness: within(s.roughness), occlusion: within(s.occlusion), glow: s.glow.map(within), ..s };
        let numbers = [s.metallic, s.roughness, s.occlusion, s.glow[0], s.glow[1], s.glow[2]].map(f32::to_bits);
        let key = (numbers, [s.bumps, s.rough_metal, s.occlusion_map, s.glow_map]);
        if let Some(&k) = self.surface_of.get(&key) {
            return k;
        }
        if self.surfaces.len() >= u16::MAX as usize - 1 {
            return 0;
        }
        self.surfaces.push(s);
        self.surface_of.insert(key, self.surfaces.len() as u16);
        self.surfaces.len() as u16
    }

    /// The picture in the file `name` next to the model, read once: as the model writes it, or
    /// just its file name (paths of the author's computer). As `texture`, 0 when unreadable.
    /// Beyond 4 × `MAX_TEXTURES` names no more are looked for: each is asked of the zip, the phone or
    /// the server, there or not (audit 30/12, C30b.d2).
    pub(crate) fn texture_file(&mut self, name: &str, sibling: Sibling) -> u16 {
        if let Some(&k) = self.named.get(name) {
            return k;
        }
        if self.named.len() >= 4 * MAX_TEXTURES {
            self.note_cut(Some(crate::model_export::LOST_LEFT_OUT));
            return 0;
        }
        let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
        let k = [name, base].into_iter().find_map(sibling).and_then(|d| picture(&d)).map_or(0, |p| self.keep(p));
        self.named.insert(name.to_owned(), k);
        k
    }

    /// The box around the points added so far (all of them, used or not).
    pub(crate) fn bounds(&self) -> Option<([f32; 3], [f32; 3])> {
        let finite = self.pos.iter().filter(|p| p.iter().all(|c| c.is_finite()));
        finite.fold(None, |acc, p| {
            let (mut lo, mut hi) = acc.unwrap_or((*p, *p));
            for k in 0..3 {
                (lo[k], hi[k]) = (lo[k].min(p[k]), hi[k].max(p[k]));
            }
            Some((lo, hi))
        })
    }

    pub(crate) fn finish(self, z_up: bool) -> Result<Mesh, String> {
        #[cfg(test)]
        WORK_DONE.with(|w| w.set((self.work, self.limit.offered())));
        let Builder { pos, tris, colors, uv, textures, surfaces, shine, warnings, cut, solids, .. } = self;
        let finite = |p: &[f32; 3]| p.iter().all(|c| c.is_finite());
        let tris: Vec<(usize, [u32; 3])> = tris.into_iter().enumerate().filter(|(_, t)| t.iter().all(|&v| finite(&pos[v as usize]))).collect();
        if tris.is_empty() {
            return Err(crate::occt_engine::no_surfaces());
        }
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        for &(_, t) in &tris {
            for v in t {
                let p = pos[v as usize];
                for k in 0..3 {
                    lo[k] = lo[k].min(p[k]);
                    hi[k] = hi[k].max(p[k]);
                }
            }
        }
        let center = [0, 1, 2].map(|k| (lo[k] + hi[k]) / 2.0);
        let half = [0, 1, 2].map(|k| (hi[k] - lo[k]) / 2.0);
        let radius = ((0..3).map(|k| (hi[k] - lo[k]).powi(2)).sum::<f32>().sqrt() / 2.0).max(f32::MIN_POSITIVE);
        // Points so far apart (beyond about 10^19) that the box is endless: nothing could be drawn.
        if !(radius.is_finite() && center.iter().chain(&half).all(|v| v.is_finite())) {
            return Err(crate::occt_engine::endless());
        }
        let colors = if colors.iter().any(Option::is_some) { tris.iter().map(|&(i, _)| colors.get(i).copied().flatten().unwrap_or(DEFAULT)).collect() } else { Vec::new() };
        let textured = uv.iter().any(Option::is_some);
        let (uv, tex) = if textured { tris.iter().map(|&(i, _)| uv.get(i).copied().flatten().unwrap_or(([[0.0; 2]; 3], 0))).unzip() } else { (Vec::new(), Vec::new()) };
        let shine_of = |i: usize| shine.get(i).copied().unwrap_or((0, None));
        let textures = if textured { textures } else { Vec::new() };
        // Normals worked out where the file gives none, and those triangles matte (as before, smooth).
        // ponytail: not beyond SMOOTH_MAX triangles, where the normals would take gigabytes
        let mut surfaces = surfaces;
        let missing = tris.iter().any(|&(i, _)| shine_of(i).1.is_none());
        let smooth = if missing && tris.len() <= SMOOTH_MAX { crate::model_smooth::normals(&pos, &tris.iter().map(|&(_, t)| t).collect::<Vec<_>>()) } else { Vec::new() };
        let matte = if smooth.is_empty() { 0 } else { surfaces.iter().position(|s| *s == Surface::default()).unwrap_or_else(|| { surfaces.push(Surface::default()); surfaces.len() - 1 }) as u16 + 1 };
        let pick = |k: usize, i: usize| match shine_of(i) {
            (s, Some(n)) => (s, n),
            (s, None) => (if s > 0 { s } else { matte }, smooth.get(k).copied().unwrap_or_default()),
        };
        let shiny = matte > 0 || shine.iter().any(|s| s.0 > 0);
        let (surface, normals) = if shiny { tris.iter().enumerate().map(|(k, &(i, _))| pick(k, i)).unzip() } else { (Vec::new(), Vec::new()) };
        let surfaces = if shiny { surfaces } else { Vec::new() };
        Ok(Mesh { pos, tris: tris.into_iter().map(|(_, t)| t).collect(), colors, z_up, center, radius, half, uv, tex, textures, surface, surfaces, normals, unit: None, warnings, pictures_cut: cut, solids })
    }
}

/// Puts `v` at `k` of a list kept per triangle (`Builder`): nothing while the list is empty and
/// `v` the default, else after the defaults for the triangles before.
fn pad<T: Default + PartialEq + Clone>(list: &mut Vec<T>, k: usize, v: T) {
    if list.is_empty() && v == T::default() {
        return;
    }
    list.resize(k, T::default());
    list.push(v);
}

/// The Fluent id that says warning `id` (`Mesh::warnings`) of a file made from the model, with its
/// `$name` (#179): Save as… says it on its page; Export as a 3D model… has its own message
/// (`model_view::export_notice`), the thumbnails say nothing.
pub fn saved_warning(id: &'static str) -> &'static str {
    match id {
        crate::model_gltf::NODE_AGAIN => crate::model_gltf::NODE_AGAIN_SAVED,
        crate::occt::parts::MISSING => crate::occt::parts::MISSING_SAVED,
        other => other,
    }
}

/// The lines that say the `warnings` of the model `name` of a file made from it (`saved_warning`).
pub fn saved_lines(i18n: &crate::i18n::I18n, name: &str, warnings: &[&'static str]) -> Vec<String> {
    warnings.iter().map(|&id| i18n.t_args(saved_warning(id), &[("name", name)])).collect()
}

/// Light grey with a touch of blue, as in CAD viewers.
pub const DEFAULT: [u8; 3] = [200, 205, 214];

/// Reads a file next to the model by the name the model gives it (a glTF's `.bin`, an OBJ's
/// `.mtl`), from the same source; `None` when missing or refused (`sibling_path`).
pub type Sibling<'a> = &'a dyn Fn(&str) -> Option<Vec<u8>>;

#[cfg(test)]
pub fn parse(bytes: &[u8], name: &str) -> Result<Mesh, String> {
    parse_with(bytes, name, &|_| None)
}

/// Like `parse`, reading the files next to the model through `sibling`.
pub fn parse_with(bytes: &[u8], name: &str, sibling: Sibling) -> Result<Mesh, String> {
    let mesh = read_as(bytes, name, sibling);
    if bytes.len() >= GIVE_BACK_BYTES || mesh.as_ref().is_ok_and(|m| m.tris.len() >= GIVE_BACK_TRIANGLES) {
        give_back();
    }
    let mut mesh = mesh.map_err(|e| said(name, e))?;
    if mesh.unit.is_none() {
        mesh.unit = ext(name).and_then(|e| crate::model_export::unit_written(bytes, &e)).or_else(|| unit_of(name));
    }
    Ok(mesh)
}

/// The error `e` of the model `name` as it travels: ours, sent with their id, as they are; the words
/// of a library and of the readers here, always in English, go to the log, and the user reads why
/// in their language (ERR3D, 22/12): a version of the format left out, or a file that cannot be read.
fn said(name: &str, e: String) -> String {
    if e == crate::occt::MISSING {
        return e;
    }
    log!("model not opened: {name}: {}", e.replace('\u{1}', " "));
    let words = e.to_lowercase();
    match () {
        _ if e.contains('\u{1}') => e,
        _ if words.contains("not supported") || words.contains("unsupported") => crate::occt_engine::other_version(),
        _ => crate::occt_engine::unreadable(),
    }
}

/// After reading a file this large, or a model of this many triangles, the memory freed is given
/// back to the system (`give_back`): reading takes several times what the model keeps (#191).
const GIVE_BACK_BYTES: usize = 32 << 20;
const GIVE_BACK_TRIANGLES: usize = 1_000_000;

/// The memory freed by the reading given back to the system at once. glibc keeps it for the next
/// allocations, and a model of 28 million triangles left 6 GB to the process after a reading
/// of which 0.5 GB were still used (#191, measured on Linux). Elsewhere nothing: other allocators
/// give memory back by themselves [Unverified on Windows and musl].
fn give_back() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    // SAFETY: malloc_trim only goes through glibc's free lists; it takes no pointer.
    unsafe {
        libc::malloc_trim(0);
    }
}

/// The unit a format fixes: glTF, IFC (as `ifc-lite` gives it), X3D and VRML in metres; STEP and
/// IGES in millimetres, as the CAD engine reads them. 3MF and AMF say it in the file (their readers).
fn unit_of(name: &str) -> Option<&'static str> {
    match ext(name)?.as_str() {
        "glb" | "gltf" | "ifc" | "wrl" | "wrz" | "x3d" | "x3dv" | "x3dz" | "x3dvz" => Some("m"),
        "step" | "stp" | "iges" | "igs" => Some("mm"),
        _ => None,
    }
}

/// A unit as 3MF and AMF name it, millimetres when not said.
pub(crate) fn named_unit(name: Option<&str>) -> Option<&'static str> {
    Some(match name.unwrap_or("millimeter").to_ascii_lowercase().as_str() {
        "micron" | "micrometer" => "µm",
        "millimeter" | "millimetre" => "mm",
        "centimeter" | "centimetre" => "cm",
        "meter" | "metre" => "m",
        "inch" => "in",
        "foot" | "feet" => "ft",
        _ => return None,
    })
}

fn read_as(bytes: &[u8], name: &str, sibling: Sibling) -> Result<Mesh, String> {
    // What the file unpacks (zips, gzip, compressed glTF data), in all.
    let unpacked = &crate::model_3mf::Unpacked::for_file(bytes.len());
    match ext(name).as_deref() {
        Some("stl") => stl(bytes),
        Some("obj") => obj(bytes, sibling),
        Some("ply") => crate::model_ply::read(bytes),
        Some("glb" | "gltf") => crate::model_gltf::read(bytes, sibling, unpacked),
        Some("3mf") => crate::model_3mf::read(bytes, unpacked),
        Some("ifc") => crate::model_ifc::read(bytes),
        Some("fbx") => crate::model_fbx::read(bytes, sibling),
        Some("3ds") => crate::model_3ds::read(bytes, sibling),
        Some("off") => crate::model_off::read(bytes),
        Some("amf") => crate::model_amf::read(bytes, unpacked),
        Some(e @ ("dae" | "zae")) => crate::model_dae::read(bytes, e == "zae", sibling, unpacked),
        Some("wrl" | "wrz") => crate::model_x3d::read_as(bytes, sibling, unpacked, crate::model_limit::VRML),
        Some("x3d" | "x3dv" | "x3dz" | "x3dvz") => crate::model_x3d::read_as(bytes, sibling, unpacked, crate::model_limit::X3D),
        _ if crate::occt::is_occt(name) => crate::occt::read(bytes, name, sibling),
        _ => Err("not a 3D model".into()),
    }
}

fn stl(bytes: &[u8]) -> Result<Mesh, String> {
    let n = bytes.get(80..84).map_or(0, |c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]) as usize);
    // Binary when the size matches its count, even if the header starts with "solid".
    if bytes.len() >= 84 && n.checked_mul(50).and_then(|b| b.checked_add(84)) == Some(bytes.len()) {
        return stl_binary(bytes, n);
    }
    // Counted before stl_io reads it all (`model_limit`).
    let limit = stl_limit(bytes)?;
    // "solid" then a line break or a tab, without a name: stl_io takes it for binary.
    let named;
    let bytes = match bytes.strip_prefix(b"solid") {
        Some(rest) if rest.first().is_some_and(|c| *c != b' ') => {
            named = [&b"solid model"[..], rest].concat();
            &named[..]
        }
        _ => bytes,
    };
    let m = stl_io::read_stl(&mut Cursor::new(bytes)).map_err(|e| e.to_string())?;
    let mut b = Builder::up_to(limit);
    let tris = m.faces.iter().map(|f| f.vertices.map(|v| v as u32));
    b.add(m.vertices.iter().map(|v| v.0).collect(), tris, |_| None)?;
    b.finish(true)
}

/// The cap of an STL whose size does not match the count of a binary one: an STL in text, counted
/// first (`model_limit::STL_TEXT`), unless it has no facet in text: then a binary STL with bytes
/// after its triangles, which stl_io reads as binary (`model_limit::STL`).
fn stl_limit(bytes: &[u8]) -> Result<crate::model_limit::Limit, String> {
    let counted = crate::model_limit::stl_text_triangles(bytes);
    crate::model_limit::STL_TEXT.check(counted)?;
    Ok(if counted > 0 { crate::model_limit::STL_TEXT } else { crate::model_limit::STL })
}

/// Binary STL, with the colours of its triangles: Materialise's ("COLOR=" in the header, red in
/// the low bits, bit 15 off when the triangle has one) or VisCAM's (bit 15 on, blue in the low bits).
fn stl_binary(bytes: &[u8], n: usize) -> Result<Mesh, String> {
    crate::model_limit::STL.check(n)?;
    let materialise = bytes[..80].windows(6).any(|w| w == b"COLOR=");
    let f = |c: &[u8], i: usize| f32::from_le_bytes([c[i], c[i + 1], c[i + 2], c[i + 3]]);
    let five = |v: u16| ((v & 31) as u32 * 255 / 31) as u8;
    let mut pos = Vec::with_capacity(n * 3);
    let mut colors = Vec::with_capacity(n);
    for c in bytes[84..].as_chunks::<50>().0.iter().take(n) {
        for k in 0..3 {
            pos.push([f(c, 12 + k * 12), f(c, 16 + k * 12), f(c, 20 + k * 12)]);
        }
        let a = u16::from_le_bytes([c[48], c[49]]);
        colors.push(match (materialise, a & 0x8000 != 0) {
            (true, false) => Some([five(a), five(a >> 5), five(a >> 10)]),
            (false, true) => Some([five(a >> 10), five(a >> 5), five(a)]),
            _ => None,
        });
    }
    let mut b = Builder::up_to(crate::model_limit::STL);
    b.add(pos, (0..n as u32).map(|i| [i * 3, i * 3 + 1, i * 3 + 2]), |i| colors[i])?;
    b.finish(true)
}

/// Why a file next to a model was not read, when it is there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Unread {
    /// More than this many bytes, with those read before for the same model.
    TooLarge(u64),
    /// A link out of the model's folder.
    Outside,
}

thread_local! {
    /// Of the last file asked by this thread (`loader::siblings`).
    pub(crate) static UNREAD: std::cell::Cell<Option<Unread>> = const { std::cell::Cell::new(None) };
}

/// The file a model names next to itself, as a path of the same source: `rel` is relative to
/// the model's folder, may be percent-encoded (glTF URIs), and may not leave that folder.
pub fn sibling_path(model: &str, rel: &str) -> Option<String> {
    let rel = percent_decoded(rel)?.replace('\\', "/");
    let parts: Vec<&str> = rel.split('/').filter(|p| !p.is_empty() && *p != ".").collect();
    let refused = outside(&rel) || parts.is_empty();
    (!refused).then(|| format!("{}{}", crate::source::parent(model), parts.join("/")))
}

/// `sibling_path` in a folder of Windows (`windows`: `source::windows_folder`), where a name kept for
/// a device (`COM1.bin`, `NUL.png`) or changed when it is opened (`a.png.`) is refused too.
pub(crate) fn sibling_on(windows: bool, model: &str, rel: &str) -> Option<String> {
    let path = sibling_path(model, rel)?;
    let named = path[crate::source::parent(model).len()..].split('/').all(crate::source::windows_name);
    (!windows || named).then_some(path)
}

/// Whether a name a model gives for a file next to it points out of the model's folder, which
/// `sibling_path` refuses: a folder above (`..`), a whole path, or an address (`http:`, `C:`).
pub(crate) fn leaves_folder(rel: &str) -> bool {
    percent_decoded(rel).is_some_and(|r| outside(&r.replace('\\', "/")))
}

/// `leaves_folder` for a name already decoded, with `/` between its folders.
fn outside(rel: &str) -> bool {
    rel.starts_with('/') || rel.contains(':') || rel.split('/').any(|p| p == "..")
}

pub(crate) fn percent_decoded(s: &str) -> Option<String> {
    let mut out = Vec::with_capacity(s.len());
    let mut bytes = s.bytes();
    while let Some(b) = bytes.next() {
        if b == b'%' {
            let hex = [bytes.next()?, bytes.next()?];
            out.push(u8::from_str_radix(std::str::from_utf8(&hex).ok()?, 16).ok()?);
        } else {
            out.push(b);
        }
    }
    String::from_utf8(out).ok()
}

/// With the colours of its materials (`Kd` of the `.mtl` files it names) or of its vertices,
/// their pictures (`map_Kd`) and the rest of the material (`model_mtl`: highlight, glow, normal map).
fn obj(bytes: &[u8], sibling: Sibling) -> Result<Mesh, String> {
    // Counted before tobj reads it all (`model_limit`).
    let text = utf8(bytes);
    crate::model_limit::OBJ.check(crate::model_limit::obj_triangles(text.as_bytes()))?;
    let options = tobj::LoadOptions { triangulate: true, single_index: true, ignore_points: true, ignore_lines: true };
    let mtl = |p: &std::path::Path| match p.to_str().and_then(sibling) {
        Some(data) => tobj::load_mtl_buf(&mut Cursor::new(crate::model_mtl::whole_colours(&utf8(&data)).as_bytes())),
        None => Err(tobj::LoadError::OpenFileFailed),
    };
    let (models, materials) = tobj::load_obj_buf(&mut Cursor::new(text.as_bytes()), &options, mtl).map_err(|e| e.to_string())?;
    let materials = materials.unwrap_or_default();
    let mut b = Builder::up_to(crate::model_limit::OBJ);
    let mut surfaces: std::collections::HashMap<usize, u16> = std::collections::HashMap::new();
    for m in models {
        let id = m.mesh.material_id;
        let surface = id.and_then(|i| Some((i, materials.get(i)?))).map_or(0, |(i, mat)| *surfaces.entry(i).or_insert_with(|| crate::model_mtl::surface(mat, &mut b, sibling).map_or(0, |s| b.surface(s))));
        let m = m.mesh;
        let pos = m.positions.as_chunks::<3>().0.to_vec();
        let tris: Vec<[u32; 3]> = m.indices.as_chunks::<3>().0.to_vec();
        let vc: Vec<[f32; 3]> = m.vertex_color.as_chunks::<3>().0.to_vec();
        let mat = m.material_id.and_then(|i| materials.get(i));
        // "map_Kd -s 1 1 1 wood.png": the options before the name.
        let map = mat.and_then(|mat| mat.diffuse_texture.as_deref()).map(|t| if t.starts_with('-') { t.rsplit(' ').next().unwrap_or(t) } else { t });
        let tex = map.map_or(0, |t| b.texture_file(t, sibling));
        let uv: Vec<[f32; 2]> = m.texcoords.as_chunks::<2>().0.iter().map(|&[u, v]| [u, 1.0 - v]).collect();
        // The picture alone, as 3D programs show it (Kd is often a leftover grey).
        let kd = if tex > 0 && !uv.is_empty() { Some([1.0; 3]) } else { mat.and_then(|mat| mat.diffuse) };
        let to_u8 = |c: [f32; 3]| c.map(|v| (v.clamp(0.0, 1.0) * 255.0) as u8);
        let colors = |i: usize| average(&vc, tris[i]).or(kd).map(to_u8);
        let corners = |i: usize| {
            let c = tris[i].map(|v| uv.get(v as usize).copied());
            c.iter().all(Option::is_some).then(|| (c.map(Option::unwrap_or_default), tex))
        };
        // The file's normals with a material that has a surface; matte, as before, worked out.
        let normals: Vec<[f32; 3]> = if surface > 0 { m.normals.as_chunks::<3>().0.to_vec() } else { Vec::new() };
        let shine = |i: usize| {
            let n = tris[i].map(|v| normals.get(v as usize).copied());
            (corners(i), surface, n.iter().all(Option::is_some).then(|| n.map(Option::unwrap_or_default)))
        };
        b.add_shiny(pos, tris.clone(), colors, shine)?;
    }
    b.finish(false)
}

/// The average colour of a triangle's vertices, if they have colours.
pub(crate) fn average(colors: &[[f32; 3]], t: [u32; 3]) -> Option<[f32; 3]> {
    let c = t.map(|v| colors.get(v as usize));
    let [Some(a), Some(b), Some(c)] = c else { return None };
    Some([0, 1, 2].map(|k| (a[k] + b[k] + c[k]) / 3.0))
}

/// Text files of old programs: UTF-8, UTF-16 with its mark, or else Latin-1 (3ds Max's OBJ).
pub(crate) fn utf8(bytes: &[u8]) -> std::borrow::Cow<'_, str> {
    if bytes.starts_with(&[0xFF, 0xFE]) || bytes.starts_with(&[0xFE, 0xFF]) {
        return crate::model_3mf::text(bytes).into();
    }
    match std::str::from_utf8(bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes)) {
        Ok(s) => s.into(),
        Err(_) => bytes.iter().map(|&b| b as char).collect::<String>().into(),
    }
}

/// Column-major, as glTF writes it.
pub(crate) type Mat4 = [[f32; 4]; 4];
pub(crate) const IDENTITY: Mat4 = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]];

pub(crate) fn mul(a: &Mat4, b: &Mat4) -> Mat4 {
    std::array::from_fn(|c| std::array::from_fn(|r| (0..4).map(|k| a[k][r] * b[c][k]).sum()))
}

pub(crate) fn apply(m: &Mat4, p: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|r| m[0][r] * p[0] + m[1][r] * p[1] + m[2][r] * p[2] + m[3][r])
}

/// A turn of `angle` radians about `axis` (right-handed).
pub(crate) fn rotation(axis: [f32; 3], angle: f32) -> Mat4 {
    let len = (axis[0] * axis[0] + axis[1] * axis[1] + axis[2] * axis[2]).sqrt().max(f32::MIN_POSITIVE);
    let [x, y, z] = axis.map(|v| v / len);
    let (s, c) = angle.sin_cos();
    let t = 1.0 - c;
    [[t * x * x + c, t * x * y + s * z, t * x * z - s * y, 0.0], [t * x * y - s * z, t * y * y + c, t * y * z + s * x, 0.0], [t * x * z + s * y, t * y * z - s * x, t * z * z + c, 0.0], [0.0, 0.0, 0.0, 1.0]]
}


#[cfg(test)]
pub(crate) mod said_tests;

#[cfg(test)]
pub(crate) mod tests {
    /// A PNG of one grey, a byte a pixel: a few KB.
    pub(crate) fn grey_png(w: u32, h: u32) -> Vec<u8> {
        let mut png = Vec::new();
        image::GrayImage::from_pixel(w, h, image::Luma([90])).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        png
    }

    /// Audit 30/12, N56.1: a picture of a material became RGBA at its full size before it was made
    /// smaller: one in grey, a byte a pixel, took five times what the library allows it (2.5 GB for a
    /// file of 1 MB), and a glTF reads three together. Here 4096 × 4096, 16 MB decoded: 80 MB
    /// before. The three ways a picture is read, on the thread that counts.
    #[test]
    fn a_large_grey_picture_is_made_smaller_before_its_colours() {
        let png = grey_png(4096, 4096);
        let next = |n: &str| (n == "a.png").then(|| png.clone());
        let mut b = super::Builder::default();
        let (k, peak) = crate::test_alloc::peak(|| b.texture_file("a.png", &next));
        assert_eq!((k, b.textures[0].dimensions(), b.cut.as_slice()), (1, (2048, 2048), &[crate::model_export::LOST_SMALLER][..]));
        assert_eq!(b.textures[0].get_pixel(2047, 5).0, [90, 90, 90, 255]);
        assert!(peak < 48 << 20, "a picture next to the model: {peak} bytes held");
        let obj = "mtllib a.mtl\nv 0 0 0\nv 1 0 0\nv 0 1 0\nusemtl m\nf 1 2 3\n";
        let files = |n: &str| if n == "a.mtl" { Some(b"newmtl m\nnorm a.png\n".to_vec()) } else { next(n) };
        let (r, peak) = crate::test_alloc::peak(|| super::parse_with(obj.as_bytes(), "a.obj", &files).map(|m| m.tris.len()));
        assert_eq!(r, Ok(1));
        assert!(peak < 48 << 20, "a normal map: {peak} bytes held");
        let gltf = r#"{"asset":{"version":"2.0"},"buffers":[{"uri":"data:application/octet-stream;base64,AAAAAAAAAAAAAAAAAACAPwAAAAAAAAAAAAAAAAAAgD8AAAAA","byteLength":36}],"bufferViews":[{"buffer":0,"byteLength":36}],"accessors":[{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","max":[1,1,0],"min":[0,0,0]}],"images":[{"uri":"a.png"}],"textures":[{"source":0}],"materials":[{"pbrMetallicRoughness":{"baseColorTexture":{"index":0}}}],"meshes":[{"primitives":[{"attributes":{"POSITION":0},"material":0}]}],"nodes":[{"mesh":0}],"scenes":[{"nodes":[0]}],"scene":0}"#;
        // One thread for the pictures, the one that counts.
        let one = rayon::ThreadPoolBuilder::new().num_threads(1).build().unwrap();
        let (r, peak) = one.install(|| crate::test_alloc::peak(|| super::parse_with(gltf.as_bytes(), "a.gltf", &|n| (n == "a.png").then(|| png.clone())).map(|m| m.tris.len())));
        assert_eq!(r, Ok(1));
        assert!(peak < 48 << 20, "a glTF: {peak} bytes held");
    }

    /// Audit 30/12, N56.1 (N56.d2, N56.d3): a picture of a material has a cap on its sides too, not
    /// only on its pixels; one beyond is left out, and the end of an export says so.
    #[test]
    fn a_picture_too_long_on_a_side_is_left_out() {
        for (w, h, shown) in [(16_384, 1, true), (1, 16_384, true), (16_385, 1, false), (1, 16_385, false), (3_000_000, 1, false)] {
            let mut b = super::Builder::default();
            let k = b.texture_file("a.png", &|_| Some(grey_png(w, h)));
            assert_eq!((k, b.cut.as_slice()), if shown { (1, &[crate::model_export::LOST_SMALLER][..]) } else { (0, &[crate::model_export::LOST_LEFT_OUT][..]) }, "{w} × {h}");
            assert_eq!(b.textures.first().map(|t| t.dimensions()), shown.then_some((w.min(2048), h.min(2048))), "{w} × {h}");
        }
    }

    /// Audit 30/12, C30b.d2: each picture a model names is looked for next to it, in its zip, on the
    /// phone or on the server; a model that names more and more of them, none there, no longer goes on
    /// asking.
    #[test]
    fn pictures_not_there_are_not_asked_for_without_end() {
        let asked = std::cell::RefCell::new(std::collections::HashSet::new());
        let mut b = super::Builder::default();
        for i in 0..1000 {
            let next = |n: &str| {
                asked.borrow_mut().insert(n.to_string());
                None
            };
            assert_eq!(b.texture_file(&format!("made-up-{i}.png"), &next), 0);
        }
        assert_eq!(asked.borrow().len(), 4 * super::MAX_TEXTURES);
        assert_eq!(b.cut, [crate::model_export::LOST_LEFT_OUT]);
    }

    /// Audit 30/12, C30b.d3: a surface was compared with all those before it, up to 65,534, at each
    /// part placed; now it is found by its numbers. One that is not a number, never the same as
    /// itself, added a surface each time.
    #[test]
    fn a_surface_is_found_by_its_numbers() {
        let mut b = super::Builder::default();
        let odd = super::Surface { roughness: f32::NAN, ..Default::default() };
        let glossy = super::Surface { roughness: 0.25, ..Default::default() };
        assert_eq!([odd, glossy, odd, glossy].map(|s| b.surface(s)), [1, 2, 1, 2]);
        assert_eq!(b.surfaces.len(), 2);
    }

    /// D1: a binary STL with a byte after its triangles is read by stl_io as binary, at the cap
    /// of binary STL, not at the one of STL in text.
    #[test]
    fn binary_stl_with_bytes_after_d1() {
        let mut stl = vec![0u8; 84];
        stl[80] = 1;
        for v in [[0.0f32; 3], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]] {
            stl.extend(v.iter().flat_map(|c| c.to_le_bytes()));
        }
        stl.extend([0, 0, 0]);
        assert_eq!(stl_limit(&stl), Ok(crate::model_limit::STL));
        assert_eq!(parse(&stl, "a.stl").map(|m| m.tris.len()), Ok(1));
        let text = b"solid a\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendloop\nendfacet\nendsolid a\n";
        assert_eq!(stl_limit(text), Ok(crate::model_limit::STL_TEXT));
    }

    use super::*;

    /// Every 3D model and CAD extension EyeCanSee reads is in Windows' "Open with" (the installer,
    /// and through it the MSIX): STEP, IGES and BREP were missing until 2026-11-02.
    #[test]
    fn open_with_on_windows() {
        let iss = include_str!("../tools/eyecansee.iss");
        for e in MODEL.iter().chain(crate::cad::CAD).chain(crate::occt::OCCT) {
            assert!(iss.contains(&format!("Software\\Classes\\.{e}\\OpenWithProgids")), "{e} missing from eyecansee.iss");
        }
    }

    const CUBE_OBJ: &str = "v 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nv 0 0 1\nv 1 0 1\nv 1 1 1\nv 0 1 1\nf 1 2 3 4\nf 5 6 7 8\nf 1 2 6 5\nf 2 3 7 6\nf 3 4 8 7\nf 4 1 5 8\n";

    #[test]
    fn obj_quads_become_triangles() {
        let m = parse(CUBE_OBJ.as_bytes(), "cube.OBJ").unwrap();
        assert_eq!((m.pos.len(), m.tris.len()), (8, 12));
        assert_eq!(m.center, [0.5; 3]);
        assert!((m.radius - 3f32.sqrt() / 2.0).abs() < 1e-6);
        assert!(m.colors.is_empty() && !m.z_up);
    }

    #[test]
    fn ascii_stl_and_ply_with_colours_and_strips() {
        let stl = "solid t\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendloop\nendfacet\nendsolid t\n";
        let m = parse(stl.as_bytes(), "t.stl").unwrap();
        assert_eq!((m.tris.len(), m.z_up), (1, true));
        let ply = "ply\nformat ascii 1.0\nelement vertex 4\nproperty float x\nproperty float y\nproperty float z\nproperty uchar red\nproperty uchar green\nproperty uchar blue\nelement face 1\nproperty list uchar int vertex_indices\nelement tristrips 1\nproperty list int int vertex_indices\nend_header\n0 0 0 255 0 0\n1 0 0 255 0 0\n1 1 0 255 0 0\n0 1 0 0 0 255\n4 0 1 2 3\n5 0 1 2 -1 3\n";
        let m = parse(ply.as_bytes(), "q.ply").unwrap();
        // The quad fan (2) and the strip 0 1 2 (1); "-1 3" alone is no triangle.
        assert_eq!(m.tris, vec![[0, 1, 2], [0, 2, 3], [0, 1, 2]]);
        assert_eq!(m.colors[0], [255, 0, 0]);
        assert_eq!(m.colors[1], [170, 0, 85]);
    }

    #[test]
    fn files_next_to_the_model() {
        assert_eq!(sibling_path("phone/DCIM/a.gltf", "a%20b.bin").as_deref(), Some("phone/DCIM/a b.bin"));
        assert_eq!(sibling_path("d/a.obj", "./tex\\m.mtl").as_deref(), Some("d/tex/m.mtl"));
        for bad in ["../x.bin", "a/../../x", "/etc/passwd", "C:/x.bin", "https://h/x.bin", "%2", ""] {
            assert_eq!(sibling_path("d/a.gltf", bad), None, "{bad}");
        }
        // C30.d7: names that Windows keeps for its devices or changes, only in its folders.
        for bad in ["COM1.bin", "NUL.png", "tex/aux.png", "a.png.", "a.png "] {
            assert_eq!((sibling_on(true, "CON/a.gltf", bad), sibling_on(false, "CON/a.gltf", bad).is_some()), (None, true), "{bad}");
        }
        assert_eq!(sibling_on(true, "CON/a.gltf", "tex/wood.png").as_deref(), Some("CON/tex/wood.png"));
        // An OBJ with its materials: each group in the colour of its material.
        let obj = "mtllib m.mtl\nv 0 0 0\nv 1 0 0\nv 0 1 0\nusemtl red\nf 1 2 3\no b\nusemtl blue\nf 1 3 2\n";
        let mtl = |name: &str| (name == "m.mtl").then(|| b"newmtl red\nKd 1 0 0\nnewmtl blue\nKd 0 0 1\n".to_vec());
        let m = parse_with(obj.as_bytes(), "x.obj", &mtl).unwrap();
        assert_eq!(m.colors, vec![[255, 0, 0], [0, 0, 255]]);
        // Without the .mtl it still opens, uncoloured.
        assert!(parse(obj.as_bytes(), "x.obj").unwrap().colors.is_empty());
        // Its picture (map_Kd, with options and a Windows path), upside down as OBJ counts V.
        let obj = "mtllib m.mtl\nv 0 0 0\nv 1 0 0\nv 0 1 0\nvt 0 0\nvt 1 0\nvt 0 1\nusemtl t\nf 1/1 2/2 3/3\n";
        let mut png = Vec::new();
        image::RgbaImage::from_pixel(2, 2, image::Rgba([0, 255, 0, 255])).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let next = |name: &str| match name {
            "m.mtl" => Some(b"newmtl t\nKd 0.5 0.5 0.5\nmap_Kd -s 1 1 1 .\\tex\\grass.png\n".to_vec()),
            "grass.png" => Some(png.clone()),
            _ => None,
        };
        let m = parse_with(obj.as_bytes(), "x.obj", &next).unwrap();
        assert_eq!((m.tex.clone(), m.textures.len(), m.colors.clone()), (vec![1], 1, vec![[255, 255, 255]]));
        assert_eq!(m.uv[0], [[0.0, 1.0], [1.0, 1.0], [0.0, 0.0]]);
        // A .gltf whose triangle is in the .bin next to it.
        let gltf = r#"{"asset":{"version":"2.0"},"buffers":[{"uri":"tri%20data.bin","byteLength":36}],"bufferViews":[{"buffer":0,"byteLength":36}],"accessors":[{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","min":[0,0,0],"max":[1,1,0]}],"meshes":[{"primitives":[{"attributes":{"POSITION":0}}]}],"nodes":[{"mesh":0}],"scenes":[{"nodes":[0]}],"scene":0}"#;
        let bin: Vec<u8> = [0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0].iter().flat_map(|f| f.to_le_bytes()).collect();
        let next = |name: &str| (name == "tri%20data.bin").then(|| bin.clone());
        assert_eq!(parse_with(gltf.as_bytes(), "t.gltf", &next).unwrap().tris.len(), 1);
        assert!(parse(gltf.as_bytes(), "t.gltf").is_err());
    }

    #[test]
    fn a_point_cloud_becomes_dots() {
        let ply = "ply\nformat ascii 1.0\nelement vertex 2\nproperty float x\nproperty float y\nproperty float z\nproperty uchar red\nproperty uchar green\nproperty uchar blue\nend_header\n0 0 0 255 0 0\n1 0 0 0 0 255\n";
        let m = parse(ply.as_bytes(), "scan.ply").unwrap();
        assert_eq!((m.tris.len(), m.colors[0], m.colors[7]), (8, [255, 0, 0], [0, 0, 255]));
    }

    #[test]
    fn stl_without_a_name_and_with_colours() {
        let ascii = b"solid\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendloop\nendfacet\nendsolid\n";
        assert_eq!(parse(ascii, "a.stl").unwrap().tris.len(), 1);
        // A binary file whose header starts with "solid", one red triangle (VisCAM: bit 15, red high).
        let mut bin = b"solid but binary".to_vec();
        bin.resize(80, 0);
        bin.extend(1u32.to_le_bytes());
        bin.extend([0.0f32, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0].iter().flat_map(|v| v.to_le_bytes()));
        bin.extend((0x8000u16 | (31 << 10)).to_le_bytes());
        let m = parse(&bin, "b.stl").unwrap();
        assert_eq!((m.tris.len(), m.colors[0]), (1, [255, 0, 0]));
    }

    #[test]
    fn bad_indices_and_empty_files_refused() {
        // Audit 6.21: points so far apart that the box around them is endless.
        assert!(parse(b"v -1e38 0 0\nv 1e38 0 0\nv 0 1e38 0\nf 1 2 3\n", "far.obj").is_err());
        assert!(parse(b"v 0 0 0\nf 1 2 3\n", "x.obj").is_err());
        assert!(parse(b"", "x.stl").is_err());
        assert!(parse(b"{}", "x.gltf").is_err());
        assert!(is_model("a.GLB") && is_model("b.3mf") && !is_model("c.png"));
    }

    /// Audit 4.15 (e): the renderers (`render_gpu`, `render3d`), the exports and the measures index
    /// `Mesh::pos` with the triangles' numbers as they are. Each reader, given triangles that point
    /// outside its points (or at a point that is not a number), gives only triangles inside.
    #[test]
    fn triangles_point_inside() {
        let files: [(&str, &[u8]); 7] = [
            ("x.obj", b"v 0 0 0\nv 1 0 0\nv 0 1 0\nv nan 0 0\nf 1 2 3\nf 1 2 4\n"),
            ("x.ply", b"ply\nformat ascii 1.0\nelement vertex 3\nproperty float x\nproperty float y\nproperty float z\nelement face 2\nproperty list uchar int vertex_indices\nend_header\n0 0 0\n1 0 0\n0 1 0\n3 0 1 2\n3 0 1 9\n"),
            ("x.off", b"OFF\n3 2 0\n0 0 0\n1 0 0\n0 1 0\n3 0 1 2\n3 0 1 9\n"),
            ("x.amf", b"<amf><object id='1'><mesh><vertices><vertex><coordinates><x>0</x><y>0</y><z>0</z></coordinates></vertex><vertex><coordinates><x>1</x><y>0</y><z>0</z></coordinates></vertex><vertex><coordinates><x>0</x><y>1</y><z>0</z></coordinates></vertex></vertices><volume><triangle><v1>0</v1><v2>1</v2><v3>2</v3></triangle><triangle><v1>0</v1><v2>1</v2><v3>9</v3></triangle></volume></mesh></object></amf>"),
            ("x.x3d", b"<X3D><Scene><Shape><IndexedFaceSet coordIndex='0 1 2 -1 0 1 9 -1 0 1 16777217 -1'><Coordinate point='0 0 0 1 0 0 0 1 0'/></IndexedFaceSet></Shape></Scene></X3D>"),
            ("x.wrl", b"#VRML V2.0 utf8\nShape { geometry IndexedTriangleSet { index [ 0 1 2 0 1 9 ] coord Coordinate { point [ 0 0 0, 1 0 0, 0 1 0 ] } } }"),
            ("x.dae", b"<COLLADA><library_geometries><geometry id='g'><mesh><source id='p'><float_array id='pa' count='9'>0 0 0 1 0 0 0 1 0</float_array><technique_common><accessor source='#pa' count='3' stride='3'/></technique_common></source><vertices id='v'><input semantic='POSITION' source='#p'/></vertices><triangles count='2'><input semantic='VERTEX' source='#v' offset='0'/><p>0 1 2 0 1 9</p></triangles></mesh></geometry></library_geometries><library_visual_scenes><visual_scene id='s'><node><instance_geometry url='#g'/></node></visual_scene></library_visual_scenes><scene><instance_visual_scene url='#s'/></scene></COLLADA>"),
        ];
        for (name, bytes) in files {
            let m = parse(bytes, name).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(m.tris.len(), 1, "{name}");
            assert!(m.tris.iter().flatten().all(|&v| (v as usize) < m.pos.len() && m.pos[v as usize].iter().all(|c| c.is_finite())), "{name}");
        }
    }

    /// Every model under `EYECANSEE_MODELS` read and drawn into `EYECANSEE_MODELS_OUT` (PNG), with times.
    #[test]
    #[ignore = "models of your own: EYECANSEE_MODELS"]
    fn models_live() {
        let (dir, out) = (std::env::var("EYECANSEE_MODELS").expect("EYECANSEE_MODELS"), std::env::var("EYECANSEE_MODELS_OUT").expect("EYECANSEE_MODELS_OUT"));
        let mut failed = Vec::new();
        for sub in std::fs::read_dir(&dir).unwrap().flatten().filter(|s| s.path().is_dir()) {
            for f in std::fs::read_dir(sub.path()).unwrap().flatten() {
                let name = f.file_name().to_string_lossy().to_string();
                if !is_model(&name) {
                    continue;
                }
                let bytes = std::fs::read(f.path()).unwrap();
                let path = f.path().to_string_lossy().to_string();
                let next = |rel: &str| sibling_path(&path, rel).and_then(|p| std::fs::read(p).ok());
                let t = std::time::Instant::now();
                match parse_with(&bytes, &name, &next) {
                    Ok(m) => {
                        let read = t.elapsed();
                        let t = std::time::Instant::now();
                        let img = crate::render3d::render(&m, &Default::default(), 800, 600, 2);
                        println!("{name}: {} triangles, {} pictures, read {read:.0?}, drawn {:.0?}", m.tris.len(), m.textures.len(), t.elapsed());
                        img.save(format!("{out}/{name}.png")).unwrap();
                    }
                    Err(e) => {
                        println!("{name}: ERROR {e}");
                        failed.push(name);
                    }
                }
            }
        }
        println!("failed: {failed:?}");
    }

    /// Audit 27/11, D.6: what reading each 3MF, AMF, Collada, X3D and VRML under
    /// `EYECANSEE_MODELS` (and its folders) goes over (`Builder::work`), against its cap: none
    /// refused, and the most of them all, for `WORK_TIMES`.
    #[test]
    #[ignore = "models of your own: EYECANSEE_MODELS"]
    fn audit_d6_work_live() {
        let dir = std::env::var("EYECANSEE_MODELS").expect("EYECANSEE_MODELS");
        let (mut stack, mut most) = (vec![std::path::PathBuf::from(dir)], (0.0f64, String::new()));
        while let Some(d) = stack.pop() {
            for f in std::fs::read_dir(&d).unwrap().flatten() {
                let path = f.path();
                if path.is_dir() {
                    stack.push(path);
                    continue;
                }
                let name = path.file_name().unwrap().to_string_lossy().to_string();
                let ext = name.rsplit('.').next().unwrap_or("").to_lowercase();
                if !["3mf", "amf", "dae", "zae", "x3d", "x3dv", "x3dz", "x3dvz", "wrl", "wrz"].contains(&ext.as_str()) {
                    continue;
                }
                let bytes = std::fs::read(&path).unwrap();
                let full = path.to_string_lossy().to_string();
                let next = |rel: &str| sibling_path(&full, rel).and_then(|p| std::fs::read(p).ok());
                WORK_DONE.with(|w| w.set((0, 0)));
                let r = parse_with(&bytes, &name, &next).map(|m| m.tris.len());
                let (work, offered) = WORK_DONE.with(std::cell::Cell::get);
                let times = work as f64 / offered.max(1) as f64;
                println!("WORK {name}: {r:?}, work {work}, {times:.4} times the offered cap");
                assert!(!r.as_ref().is_err_and(|e| e.starts_with(crate::model_limit::WORK)), "{name}");
                if times > most.0 {
                    most = (times, name);
                }
            }
        }
        println!("WORK most: {:.4} times the offered cap ({}), cap {WORK_TIMES}", most.0, most.1);
    }

    #[test]
    fn gltf_matrices() {
        let t: Mat4 = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [5.0, 0.0, 0.0, 1.0]];
        let s: Mat4 = [[2.0, 0.0, 0.0, 0.0], [0.0, 2.0, 0.0, 0.0], [0.0, 0.0, 2.0, 0.0], [0.0, 0.0, 0.0, 1.0]];
        // Scaled first, then moved.
        assert_eq!(apply(&mul(&t, &s), [1.0, 1.0, 1.0]), [7.0, 2.0, 2.0]);
    }

    /// Audit 6.6: `Builder` limits the triangles, not the points. A .gltf of 2 KB with a mesh of
    /// 100 points and one triangle that points outside them (dropped), placed 10^7 times by seven
    /// levels of nodes with the next one as child ten times: 12 GB of points and no triangle.
    /// It must be refused before the memory is full. `AUDIT_N` = fewer levels, to measure how the
    /// memory grows. Run alone, with a ceiling on the memory.
    #[test]
    fn audit_6_6_builder_points() {
        let levels: u32 = std::env::var("AUDIT_N").ok().and_then(|v| v.parse().ok()).unwrap_or(7);
        // 1200 bytes of zeros (100 points) and 12 of 0xFF (three indices of 4 294 967 295), in base64.
        let data = format!("{}{}", "A".repeat(1600), "/".repeat(16));
        let nodes: Vec<String> = (1..=levels).map(|k| format!(r#"{{"children":[{}]}}"#, vec![k.to_string(); 10].join(","))).collect();
        let gltf = format!(
            r#"{{"asset":{{"version":"2.0"}},"buffers":[{{"byteLength":1212,"uri":"data:application/octet-stream;base64,{data}"}}],"bufferViews":[{{"buffer":0,"byteLength":1200}},{{"buffer":0,"byteOffset":1200,"byteLength":12}}],"accessors":[{{"bufferView":0,"componentType":5126,"count":100,"type":"VEC3","min":[0,0,0],"max":[0,0,0]}},{{"bufferView":1,"componentType":5125,"count":3,"type":"SCALAR"}}],"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}},"indices":1}}]}}],"nodes":[{},{{"mesh":0}}],"scenes":[{{"nodes":[0]}}],"scene":0}}"#,
            nodes.join(",")
        );
        println!("glTF of {} bytes, 10^{levels} placements of 100 points", gltf.len());
        let t = std::time::Instant::now();
        let r = parse(gltf.as_bytes(), "a.gltf");
        println!("ended in {:.2?}: {:?}", t.elapsed(), r.as_ref().map(|m| (m.pos.len(), m.tris.len())));
        assert!(r.is_err());
    }
}
