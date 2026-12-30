//! CAD drawings (DXF, DWG) read with `acadrust` and seen from above as an SVG picture, which
//! `decode` draws with resvg: the model space with its blocks, layers (`cad_layers`: the hidden
//! ones not drawn) and colours, line types and weights, hatch patterns, on the dark background of CAD programs.
//! The entities' points are in `cad_shape`, units and sizes in `cad_units`.
// ponytail: one picture of the whole drawing; zooming in shows its pixels, not new detail

use acadrust::entities::{Dimension, EntityType};
use acadrust::types::{Color, Vector3};
use acadrust::{CadDocument, DxfError};

use crate::cad_geom::{self, Affine, P};
use crate::cad_shape::{boundary, shape};
use crate::cad_text::{Label, gdt, label};
use crate::cad_units::insunits;
pub use crate::cad_units::{Unit, readable, size_text};

pub(crate) const CAD: &[&str] = &["dxf", "dwg", "plt", "hpgl", "hpg", "hgl"];

/// AutoCAD's model space background, and its colour 7 (white on a dark background).
pub const BACKGROUND: [u8; 3] = [33, 40, 48];
pub(crate) const WHITE: [u8; 3] = [255, 255, 255];
/// Blocks inside blocks; deeper is a loop or a damaged file.
const MAX_DEPTH: u32 = 16;
/// Points of the whole drawing, so that a damaged file cannot fill the memory.
pub(crate) const MAX_POINTS: usize = 20_000_000;
/// Pieces of pattern lines in one hatch: beyond, it is too dense to see and is filled lightly.
const MAX_PATTERN: usize = 200_000;
/// Steps of the hatch patterns of the whole drawing (`cad_geom::hatch_lines`), counted before
/// they are taken, so that a file made on purpose ends in seconds: a test drawing with three
/// dense hatches takes under a million. The hatches beyond are filled lightly.
const MAX_HATCH_WORK: usize = 1_000_000_000;
/// The model and the layouts of one file together spend at most this many times the caps of one
/// sheet (points, elements, blocks placed, hatches, SHX pens), and each sheet its own caps at
/// most (audit 27/11, D.3): a file with many layouts showing the model cannot do the work and
/// keep the drawings again for each of them. A layout beyond is left out, as one beyond its own
/// caps (`cad_layout::sheet`).
const FILE_TIMES: usize = 2;

/// What the sheets of a file read so far have spent of its caps (`FILE_TIMES`).
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Spent {
    points: usize,
    met: usize,
    placed: usize,
    hatch: usize,
    pen: usize,
}

/// What one more sheet may spend of `max` when the file has spent `spent` of it already.
fn share(max: usize, spent: usize) -> usize {
    max.min((FILE_TIMES * max).saturating_sub(spent))
}

pub fn is_cad(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, e)| CAD.contains(&e.to_lowercase().as_str()))
}

/// What is drawn, in drawing units, Y up.
#[derive(Clone, Debug)]
pub enum Item {
    Line { pts: Vec<P>, color: [u8; 3], fill: Option<f32>, stroke: Stroke },
    Text { at: P, height: f64, angle: f64, text: String, color: [u8; 3], anchor: (Anchor, Baseline) },
    /// A picture attached to the drawing: its corners (bottom-left, bottom-right, top-right,
    /// top-left) and the PNG in base64, shared by every place of the picture (audit M.1).
    Image { corners: [P; 4], png: std::sync::Arc<str> },
}

/// How a line is drawn: its dashes in drawing units (positive dash, negative gap, zero dot;
/// empty = continuous) and its weight in millimetres.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stroke {
    pub dash: Vec<f64>,
    pub weight: f32,
}

/// Between two outlines of one filled area (`Walk::area`): the SVG starts a new outline there.
const GAP: P = [f64::NAN, f64::NAN];

/// A colour too dark to see on the drawing's background (black given as RGB, black pens) is
/// drawn white, as colour 7.
pub(crate) fn visible(c: [u8; 3]) -> [u8; 3] {
    let luma = 0.3 * c[0] as f32 + 0.59 * c[1] as f32 + 0.11 * c[2] as f32;
    if luma < 40.0 { WHITE } else { c }
}

/// AutoCAD's default line weight (LWDEFAULT), drawn one pixel wide.
pub(crate) const THIN: f32 = 0.25;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Anchor {
    Start,
    Middle,
    End,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Baseline {
    Alphabetic,
    Middle,
    Hanging,
}

#[derive(Clone, Debug, Default)]
pub struct Drawing {
    /// Shared by its copies with other layers (`with_layers`).
    pub items: std::sync::Arc<Vec<Item>>,
    /// The layouts (paper space) with something on them, by name, in their tab order.
    pub sheets: Vec<(String, std::sync::Arc<Drawing>)>,
    pub(crate) points: usize,
    /// Its unit (`$INSUNITS` of DWG and DXF, millimetres for a plot), `None` when unitless.
    pub unit: Option<Unit>,
    /// Width and height AutoCAD stored ($EXTMIN, $EXTMAX), when valid: its own measure, where
    /// ours estimates the texts' width (14% too tall on a plan, 2026-11-02).
    pub(crate) extents: Option<(f64, f64)>,
    /// The layers of a DWG or DXF (none for a plot), the same list in the model and the layouts.
    pub layers: Vec<crate::cad_layers::Layer>,
    /// The sets of layers (`cad_layers::Sets`) and, for each item, the one it is on: its own layer
    /// and those of the blocks around it. An item without one is always shown.
    pub(crate) sets: Vec<Vec<u32>>,
    pub(crate) on: Vec<u32>,
    /// The box shown when some layers are (`Drawing::with_layers`), in place of what is drawn.
    pub(crate) frame: Option<[f64; 4]>,
    /// Its number and revision, for the line under the thumbnail (`cad_meta::summary`).
    pub summary: (Option<String>, Option<String>),
    /// The centres of its circles and arcs, with their set of layers, for the measures.
    pub(crate) centres: Vec<(P, u32)>,
    /// Pictures drawn as their frame only: too many to draw (`cad_image::Pictures`, audit M.5).
    pub pictures_left_out: bool,
    /// Its pictures charged among those of the drawings the viewer holds (`view_memory::Drawings`,
    /// M15.1B), given back when the drawing is let go; `None` outside the viewer.
    pub(crate) memory: Option<std::sync::Arc<crate::view_memory::Charge>>,
}

pub fn read(bytes: &[u8], name: &str) -> Result<Drawing, String> {
    read_with(bytes, name, &crate::cad_image::none)
}

/// Like `read`, with the pictures attached to the drawing read through `sibling`.
pub fn read_with(bytes: &[u8], name: &str, sibling: crate::model::Sibling) -> Result<Drawing, String> {
    read_as(bytes, name, sibling, true)
}

/// Like `read_with`, without the layouts: a picture of the drawing (thumbnail, Save as…, Convert
/// and resize) shows its model space only, and each window of a layout goes over the whole model
/// again (audit 6.14).
pub fn read_model(bytes: &[u8], name: &str, sibling: crate::model::Sibling) -> Result<Drawing, String> {
    read_as(bytes, name, sibling, false)
}

fn read_as(bytes: &[u8], name: &str, sibling: crate::model::Sibling, layouts: bool) -> Result<Drawing, String> {
    let lower = name.to_lowercase();
    if [".plt", ".hpgl", ".hpg", ".hgl"].iter().any(|e| lower.ends_with(e)) {
        return crate::cad_hpgl::read(bytes);
    }
    drawn(&document(bytes, name)?, sibling, layouts)
}

/// The document of a DWG, or of a DXF, as `acadrust` reads it.
pub(crate) fn document(bytes: &[u8], name: &str) -> Result<CadDocument, String> {
    crate::cad_dxf::document(bytes, name).map_err(|e| not_read(name, e))
}

/// The drawing of `doc`, as `read_as` gives it.
pub(crate) fn drawn(doc: &CadDocument, sibling: crate::model::Sibling, layouts: bool) -> Result<Drawing, String> {
    let (layers, index) = crate::cad_layers::table(doc);
    let index = std::rc::Rc::new(index);
    let summary = crate::cad_meta::summary(&crate::cad_meta::props(doc));
    let mut d = Drawing { unit: insunits(doc.header.insertion_units), extents: extents(doc), layers: layers.clone(), summary, ..Default::default() };
    let fonts = std::rc::Rc::new(crate::cad_text::fonts(doc, sibling));
    let mut walk = Walk::new(doc, &mut d);
    walk.sibling = sibling;
    walk.fonts = fonts.clone();
    walk.index = index.clone();
    let model: Vec<&EntityType> = doc.model_space_entities().collect();
    let model = if model.is_empty() { unplaced(doc) } else { model };
    let top = Context { t: Affine::IDENTITY, layer: None, color: WHITE, style: CONTINUOUS, depth: 0, set: 0 };
    for e in model {
        walk.entity(e, &top)?;
    }
    walk.finish()?;
    let mut spent = walk.spent();
    let mut pictures = std::mem::take(&mut walk.pictures);
    if d.items.is_empty() {
        return Err(crate::occt_engine::empty_drawing());
    }
    if layouts {
        d.sheets = crate::cad_layout::sheets(doc, sibling, &fonts, (&layers[..], &index), &mut spent, &mut pictures);
    }
    Ok(d)
}

/// The error of the drawing `name` that `acadrust` did not read: its words, always in English, go to
/// the log, and the user reads why in their language (ERR2D, 22/12), as of a model (`model::said`).
/// By the kind of the error, not by its words: those quote the file.
fn not_read(name: &str, e: DxfError) -> String {
    log!("drawing not opened: {name}: {}", e.to_string().chars().take(200).collect::<String>().escape_debug());
    match e {
        // "AC1099", "AC2.10", "MC0.0": a DWG, of a version left out. Anything else is not a DWG.
        DxfError::UnsupportedVersion(v) if v.starts_with("MC0.") || v.strip_prefix("AC").is_some_and(|n| n.starts_with(|c: char| c.is_ascii_digit())) => crate::occt_engine::other_version(),
        DxfError::Decryption(_) => crate::occt_engine::protected_drawing(),
        _ => crate::occt_engine::unreadable(),
    }
}

/// The model space's extents AutoCAD stored, when set (an unset one is ±1e20) and not empty.
fn extents(doc: &CadDocument) -> Option<(f64, f64)> {
    let (lo, hi) = (&doc.header.model_space_extents_min, &doc.header.model_space_extents_max);
    let (w, h) = (hi.x - lo.x, hi.y - lo.y);
    let set = [lo.x, lo.y, hi.x, hi.y].iter().all(|v| v.is_finite() && v.abs() < 1e19);
    (set && w > 0.0 && h > 0.0).then_some((w, h))
}

/// When the model space's list is empty (seen in an R14 DXF, where the drawing was under a
/// record named `*U`): the entities of every block that nothing inserts, outside the paper space.
fn unplaced(doc: &CadDocument) -> Vec<&EntityType> {
    let used: std::collections::HashSet<&str> = doc
        .entities()
        .filter_map(|e| match e {
            EntityType::Insert(i) => Some(i.block_name.as_str()),
            EntityType::Dimension(d) => Some(d.base().block_name.as_str()),
            EntityType::Table(t) => Some(t.block_name.as_str()),
            _ => None,
        })
        .collect();
    let drawn = |owner| {
        doc.block_records.iter().find(|b| b.handle == owner).is_none_or(|b| !used.contains(b.name.as_str()) && !b.name.to_lowercase().starts_with("*paper_space"))
    };
    doc.entities().filter(|e| drawn(e.common().owner_handle)).collect()
}

/// Where the entities of a block go: transform, the insert's layer (for entities on layer 0),
/// colour, line type and weight (for those "by block").
pub(crate) struct Context<'a> {
    pub(crate) t: Affine,
    pub(crate) layer: Option<&'a str>,
    pub(crate) color: [u8; 3],
    pub(crate) style: Style<'a>,
    pub(crate) depth: u32,
    /// The set of layers of the blocks around (`cad_layers::Sets`).
    pub(crate) set: u32,
}

/// A line type by name, its scale, and a weight in millimetres.
#[derive(Clone, Copy)]
pub(crate) struct Style<'a> {
    linetype: &'a str,
    scale: f64,
    weight: f32,
}

pub(crate) const CONTINUOUS: Style = Style { linetype: "Continuous", scale: 1.0, weight: THIN };

pub(crate) struct Walk<'a> {
    doc: &'a CadDocument,
    out: &'a mut Drawing,
    /// Inside a layout's viewport: its box on the sheet, and the layers frozen in it (lower case).
    pub(crate) clip: Option<[f64; 4]>,
    pub(crate) frozen: Vec<String>,
    /// The files next to the drawing, for its pictures.
    pub(crate) sibling: crate::model::Sibling<'a>,
    /// Lines without end (XLINE) or with one (RAY), drawn across the drawing once its size is known.
    infinite: Vec<Infinite>,
    /// The SHX fonts of the text styles (`cad_text::fonts`).
    pub(crate) fonts: std::rc::Rc<std::collections::HashMap<String, crate::cad_text::Font>>,
    /// The layers by lower-case name (`cad_layers::table`), the sets met so far, and the set of
    /// the entity being drawn, given to each item it makes.
    pub(crate) index: std::rc::Rc<std::collections::HashMap<String, u32>>,
    sets: crate::cad_layers::Sets,
    set: u32,
    /// Blocks placed so far (`block`, `model::MAX_VISITS`) and entities met (`entity`).
    placed: usize,
    met: usize,
    /// What is left of `MAX_HATCH_WORK`.
    hatch_work: usize,
    /// What the pens of the SHX texts may still do (`cad_text::strokes`), for the whole drawing.
    pen_work: usize,
    /// The pictures of the file made so far (`cad_image::Pictures`), handed from sheet to sheet.
    pub(crate) pictures: crate::cad_image::Pictures,
    /// What the sheets of the file drawn before this one spent (`after`).
    before: Spent,
}

/// Where an XLINE or RAY passes, in drawing units, and how it is drawn.
struct Infinite {
    base: P,
    dir: P,
    ray: bool,
    color: [u8; 3],
    stroke: Stroke,
    set: u32,
}

pub(crate) fn xy(v: &Vector3) -> P {
    [v.x, v.y]
}

pub(crate) fn n3(v: &Vector3) -> [f64; 3] {
    [v.x, v.y, v.z]
}

impl<'a> Walk<'a> {
    pub(crate) fn new(doc: &'a CadDocument, out: &'a mut Drawing) -> Self {
        Walk { doc, out, clip: None, frozen: Vec::new(), sibling: &crate::cad_image::none, infinite: Vec::new(), fonts: Default::default(), index: Default::default(), sets: Default::default(), set: 0, placed: 0, met: 0, hatch_work: MAX_HATCH_WORK, pen_work: MAX_POINTS, pictures: Default::default(), before: Spent::default() }
    }

    /// A walk of one more sheet of a file whose sheets drawn before spent `before`.
    pub(crate) fn after(mut self, before: Spent) -> Self {
        (self.hatch_work, self.pen_work) = (share(MAX_HATCH_WORK, before.hatch), share(MAX_POINTS, before.pen));
        self.before = before;
        self
    }

    /// What the file has spent with this sheet, for the next one (`after`).
    pub(crate) fn spent(&self) -> Spent {
        let b = self.before;
        Spent {
            points: b.points + self.out.points,
            met: b.met + self.met,
            placed: b.placed + self.placed,
            hatch: b.hatch + (share(MAX_HATCH_WORK, b.hatch) - self.hatch_work),
            pen: b.pen + (share(MAX_POINTS, b.pen) - self.pen_work),
        }
    }

    /// The points this sheet may still draw.
    fn points_left(&self) -> usize {
        share(MAX_POINTS, self.before.points).saturating_sub(self.out.points)
    }

    /// The error of a sheet beyond the points it may draw.
    fn points_over(&self) -> Result<(), String> {
        if self.out.points > share(MAX_POINTS, self.before.points) { Err(crate::model_limit::too_many(crate::model_limit::DRAWING_POINTS, MAX_POINTS)) } else { Ok(()) }
    }

    /// An item drawn, on the layers of the entity being drawn.
    fn put(&mut self, item: Item) {
        std::sync::Arc::make_mut(&mut self.out.items).push(item);
        self.out.on.push(self.set);
    }

    /// The layer an entity is drawn on, unless frozen in the viewport: layer 0 inside a block
    /// takes the insert's. Layers off or frozen in the file are drawn and hidden (`cad_layers`).
    fn layer<'b>(&self, e: &'b EntityType, ctx: &Context<'b>) -> Option<&'b str>
    where
        'a: 'b,
    {
        let own = e.common().layer.as_str();
        let name = if own == "0" { ctx.layer.unwrap_or(own) } else { own };
        (!self.frozen.iter().any(|f| f.eq_ignore_ascii_case(name))).then_some(name)
    }

    fn color(&self, c: &Color, layer: &str, ctx: &Context) -> [u8; 3] {
        let rgb = match c {
            Color::ByLayer => self.doc.layers.get(layer).and_then(|l| l.color.rgb()),
            Color::ByBlock => Some(ctx.color.into()),
            c => c.rgb(),
        };
        // 7 is black on paper and white on screen: the table gives white.
        visible(rgb.map_or(WHITE, |(r, g, b)| [r, g, b]))
    }

    /// An entity's line type and weight, "by layer" and "by block" resolved.
    fn style<'b>(&self, c: &'b acadrust::entities::EntityCommon, layer: &str, ctx: &Context<'b>) -> Style<'b>
    where
        'a: 'b,
    {
        use acadrust::types::LineWeight as W;
        let l = self.doc.layers.get(layer);
        let linetype = match c.linetype.as_str() {
            "" => l.map_or("Continuous", |l| l.line_type.as_str()),
            n if n.eq_ignore_ascii_case("ByLayer") => l.map_or("Continuous", |l| l.line_type.as_str()),
            n if n.eq_ignore_ascii_case("ByBlock") => ctx.style.linetype,
            n => n,
        };
        let mm = |w: &W| match w {
            W::Value(v) if *v >= 0 => Some(f32::from(*v) / 100.0),
            W::ByBlock => Some(ctx.style.weight),
            _ => None,
        };
        let weight = match c.line_weight {
            W::ByLayer => l.and_then(|l| mm(&l.line_weight)),
            ref w => mm(w),
        };
        let scale = if c.linetype_scale.is_finite() && c.linetype_scale > 0.0 { c.linetype_scale } else { 1.0 };
        Style { linetype, scale: if linetype.eq_ignore_ascii_case("ByBlock") { ctx.style.scale } else { scale }, weight: weight.unwrap_or(THIN) }
    }

    /// The dashes of a line type at the drawing's scale (LTSCALE) and the block's.
    fn stroke(&mut self, style: Style, t: &Affine) -> Stroke {
        let global = self.doc.header.linetype_scale;
        let global = if global.is_finite() && global > 0.0 { global } else { 1.0 };
        let dash: Vec<f64> = self.doc.line_types.get(style.linetype).map(|lt| lt.elements.iter().map(|e| e.length * global * style.scale * t.length_scale()).collect()).unwrap_or_default();
        self.met = self.met.saturating_add(dash.len() / 16);
        // Without a gap it is a continuous line.
        let dash = if dash.iter().any(|&v| v < 0.0) && dash.iter().all(|v| v.is_finite()) { dash } else { Vec::new() };
        Stroke { dash, weight: style.weight }
    }

    pub(crate) fn line(&mut self, pts: Vec<P>, t: &Affine, color: [u8; 3], fill: Option<f32>, stroke: Stroke) -> Result<(), String> {
        self.out.points += pts.len();
        self.points_over()?;
        let pts: Vec<P> = pts.into_iter().map(|p| t.apply(p)).filter(|p| p[0].is_finite() && p[1].is_finite()).collect();
        let pieces = match (self.clip, fill) {
            (None, _) => vec![pts],
            (Some(b), Some(_)) => vec![cad_geom::clip_polygon(&pts, b)],
            (Some(b), None) => cad_geom::clip_polyline(&pts, b),
        };
        for pts in pieces.into_iter().filter(|p| p.len() >= 2) {
            self.dashes(&stroke)?;
            self.put(Item::Line { pts, color, fill, stroke: stroke.clone() });
        }
        Ok(())
    }

    /// Every line drawn keeps its own dashes: those beyond the few of a real line type count among
    /// the points, in the memory they take.
    fn dashes(&mut self, stroke: &Stroke) -> Result<(), String> {
        self.out.points += stroke.dash.len().saturating_sub(16) / 2;
        self.points_over()
    }

    fn text(&mut self, t: &Affine, l: Label, color: [u8; 3]) {
        let text = l.text.trim().to_string();
        let at = t.apply(l.at);
        let height = l.height * t.length_scale();
        let outside = self.clip.is_some_and(|b| at[0] < b[0] || at[0] > b[2] || at[1] < b[1] || at[1] > b[3]);
        if text.is_empty() || !height.is_finite() || height <= 0.0 || !at[0].is_finite() || !at[1].is_finite() || outside {
            return;
        }
        // The text's direction after the transform; a mirrored text stays readable.
        let angle = t.then_inner(&Affine::rotate(l.angle)).angle();
        let style = if l.style.is_empty() { "standard".to_string() } else { l.style.to_ascii_lowercase() };
        if let Some(font) = self.fonts.get(&style) {
            let stroke = Stroke { dash: Vec::new(), weight: THIN };
            // A letter can draw nothing and still work: counted for the whole drawing.
            let mut left = self.pen_work.min(self.points_left());
            let before = left;
            let lines = crate::cad_text::strokes(font, at, height, angle, &text, l.anchor, &mut left);
            self.pen_work -= before - left;
            for pts in lines {
                let _ = self.line(pts, &Affine::IDENTITY, color, None, stroke.clone());
            }
            return;
        }
        // A text takes the memory of a short line: counted as its two points, and one more every
        // 16 letters (`entity` checks).
        self.out.points += 2 + text.len() / 16;
        self.put(Item::Text { at, height, angle, text, color, anchor: l.anchor });
    }

    pub(crate) fn entity(&mut self, e: &EntityType, ctx: &Context) -> Result<(), String> {
        // Also those that draw nothing (empty texts, hidden ones) take time, placed in many blocks.
        // As many steps as it is long to go through (`cad_shape::weight`), when it draws nothing too.
        self.met = self.met.saturating_add(1);
        if !e.common().invisible {
            self.met = self.met.saturating_add(crate::cad_shape::weight(e));
        }
        if self.met > share(MAX_POINTS, self.before.met) {
            return Err(crate::model_limit::too_many(crate::model_limit::DRAWING_ENTITIES, MAX_POINTS));
        }
        if e.common().invisible {
            return Ok(());
        }
        // Texts and pictures add their points without the check of `line`.
        self.points_over()?;
        let Some(layer) = self.layer(e, ctx) else { return Ok(()) };
        let number = self.index.get(&layer.to_lowercase()).copied();
        let set = match number {
            Some(n) => self.sets.with(self.out, ctx.set, n),
            None => ctx.set,
        };
        let outer = std::mem::replace(&mut self.set, set);
        let r = self.entity_on(e, layer, ctx);
        self.set = outer;
        r
    }

    /// An entity on its `layer`, with `self.set` its layers.
    fn entity_on(&mut self, e: &EntityType, layer: &str, ctx: &Context) -> Result<(), String> {
        let common = e.common();
        let color = self.color(&common.color, layer, ctx);
        let style = self.style(common, layer, ctx);
        let t = &ctx.t;
        if let Some((ocs, label)) = label(e) {
            self.text(&t.then_inner(&ocs), label, color);
            return Ok(());
        }
        match e {
            EntityType::Insert(i) => self.insert(i, layer, color, style, ctx),
            EntityType::Dimension(d) => self.dimension(d, layer, color, ctx),
            EntityType::Table(tb) if ctx.depth < MAX_DEPTH => {
                // A table is drawn by its block, placed like an insert.
                let dir = tb.horizontal_direction.y.atan2(tb.horizontal_direction.x);
                let local = Affine::translate(tb.insertion_point.x, tb.insertion_point.y).then_inner(&Affine::rotate(dir));
                if self.doc.block_records.get(&tb.block_name).is_none() {
                    return self.table_grid(tb, &t.then_inner(&local), color);
                }
                let inner = Context { t: t.then_inner(&local), layer: Some(layer), color, style, depth: ctx.depth + 1, set: self.set };
                self.block(&tb.block_name, &inner)
            }
            EntityType::Hatch(h) => self.hatch(h, t, color, style.weight),
            EntityType::Tolerance(x) => {
                self.tolerance(x, t, color);
                Ok(())
            }
            EntityType::MLine(m) => {
                let stroke = self.stroke(style, t);
                self.mline(m, t, color, stroke)
            }
            EntityType::XLine(_) | EntityType::Ray(_) => {
                let (base, dir, ray) = match e {
                    EntityType::XLine(x) => (xy(&x.base_point), xy(&x.direction), false),
                    EntityType::Ray(r) => (xy(&r.base_point), xy(&r.direction), true),
                    _ => unreachable!(),
                };
                let stroke = self.stroke(style, t);
                let (b, d) = (t.apply(base), t.apply([base[0] + dir[0], base[1] + dir[1]]));
                let inf = Infinite { base: b, dir: [d[0] - b[0], d[1] - b[1]], ray, color, stroke, set: self.set };
                // In a viewport its frame is the limit; elsewhere the drawing's size, at the end.
                match self.clip {
                    Some(c) => self.draw_infinite(&inf, c),
                    None => {
                        self.dashes(&inf.stroke)?;
                        self.infinite.push(inf);
                        Ok(())
                    }
                }
            }
            // Out of a layout's viewports, cutting a picture is not done: then its frame.
            EntityType::RasterImage(r) if self.clip.is_none() && let Some(png) = crate::cad_image::picture(self.doc, r, self.sibling, &mut self.pictures) => {
                let corners = crate::cad_image::corners(r).map(|p| t.apply(p));
                self.out.points += 4;
                self.put(Item::Image { corners, png });
                Ok(())
            }
            e => match shape(e) {
                Some((ocs, pts, fill)) => {
                    let stroke = self.stroke(style, t);
                    let t = t.then_inner(&ocs);
                    if let EntityType::Circle(acadrust::entities::Circle { center, .. }) | EntityType::Arc(acadrust::entities::Arc { center, .. }) = e {
                        self.centre(t.apply(xy(center)));
                    }
                    self.line(pts, &t, color, fill, stroke)
                }
                None => Ok(()),
            },
        }
    }

    /// The centre of a circle or an arc, for the measures to snap to (`cad_measure`).
    fn centre(&mut self, p: P) {
        let outside = self.clip.is_some_and(|b| p[0] < b[0] || p[0] > b[2] || p[1] < b[1] || p[1] > b[3]);
        if !outside && p[0].is_finite() && p[1].is_finite() {
            self.out.centres.push((p, self.set));
        }
    }

    fn insert(&mut self, i: &acadrust::entities::Insert, layer: &str, color: [u8; 3], style: Style, ctx: &Context) -> Result<(), String> {
        if ctx.depth >= MAX_DEPTH {
            return Ok(());
        }
        let base = self.base_point(&i.block_name);
        let ocs = Affine::ocs(n3(&i.normal));
        let (cols, rows) = (i.column_count.max(1), i.row_count.max(1));
        // An array of up to 65535 × 65535 copies: refused before placing them one by one.
        if cols as usize * rows as usize > crate::model::MAX_VISITS {
            return Err(crate::model_limit::too_many(crate::model_limit::DRAWING_PLACED, crate::model::MAX_VISITS));
        }
        for r in 0..rows {
            for c in 0..cols {
                // Array of inserts: steps along the insert's own axes, before the rotation.
                let step = Affine::rotate(i.rotation).apply([c as f64 * i.column_spacing, r as f64 * i.row_spacing]);
                let local = Affine::translate(i.insert_point.x + step[0], i.insert_point.y + step[1])
                    .then_inner(&Affine::rotate(i.rotation))
                    .then_inner(&Affine::scale(i.x_scale(), i.y_scale()))
                    .then_inner(&Affine::translate(-base[0], -base[1]));
                let inner = Context { t: ctx.t.then_inner(&ocs).then_inner(&local), layer: Some(layer), color, style, depth: ctx.depth + 1, set: self.set };
                self.block(&i.block_name, &inner)?;
            }
        }
        // Attributes are already placed in the drawing (only the block's own transform applies).
        for a in i.attributes.iter().filter(|a| !a.flags.invisible && !a.common.invisible) {
            let color = self.color(&a.common.color, layer, &Context { t: ctx.t, layer: Some(layer), color, style, depth: ctx.depth, set: self.set });
            let o = ctx.t.then_inner(&Affine::ocs(n3(&a.normal)));
            let l = Label { at: xy(&a.insertion_point), height: a.height, angle: a.rotation, text: a.value.clone(), anchor: (Anchor::Start, Baseline::Alphabetic), style: a.text_style.clone() };
            self.text(&o, l, color);
        }
        Ok(())
    }

    fn block(&mut self, name: &str, ctx: &Context) -> Result<(), String> {
        // Blocks inside blocks, each placed many times, must not take forever.
        self.placed += 1;
        if self.placed > share(crate::model::MAX_VISITS, self.before.placed) {
            return Err(crate::model_limit::too_many(crate::model_limit::DRAWING_PLACED, crate::model::MAX_VISITS));
        }
        let doc = self.doc;
        for e in doc.entities_in_block(name) {
            self.entity(e, ctx)?;
        }
        Ok(())
    }

    fn base_point(&self, name: &str) -> P {
        let record = self.doc.block_records.get(name);
        match record.and_then(|r| self.doc.get_entity(r.block_entity_handle)) {
            Some(EntityType::Block(b)) => xy(&b.base_point),
            _ => [0.0, 0.0],
        }
    }

    /// A dimension is drawn by its block (lines, arrows, text), already placed in the drawing.
    fn dimension(&mut self, d: &Dimension, layer: &str, color: [u8; 3], ctx: &Context) -> Result<(), String> {
        let base = d.base();
        if !base.block_name.is_empty() && self.doc.block_records.get(&base.block_name).is_some() && ctx.depth < MAX_DEPTH {
            let inner = Context { t: ctx.t, layer: Some(layer), color, style: ctx.style, depth: ctx.depth + 1, set: self.set };
            return self.block(&base.block_name, &inner);
        }
        let text = base.user_text.clone().filter(|t| !t.is_empty() && t != "<>").unwrap_or_else(|| format!("{:.2}", base.actual_measurement));
        let l = Label { at: xy(&base.text_middle_point), height: 2.5, angle: base.text_rotation, text, anchor: (Anchor::Middle, Baseline::Middle), style: String::new() };
        self.text(&ctx.t, l, color);
        Ok(())
    }

    /// Solid hatches filled; the others drawn with their pattern lines inside the boundaries,
    /// or filled lightly when the pattern is missing or too dense to draw.
    fn hatch(&mut self, h: &acadrust::entities::Hatch, t: &Affine, color: [u8; 3], weight: f32) -> Result<(), String> {
        let o = t.then_inner(&Affine::ocs(n3(&h.normal)));
        let bounds: Vec<Vec<P>> = h.paths.iter().map(boundary).filter(|b| b.len() >= 3).collect();
        let thin = Stroke { dash: Vec::new(), weight };
        if !h.is_solid && !h.pattern.lines.is_empty() {
            let budget = MAX_PATTERN.min(self.points_left() / 2);
            let lines: Option<Vec<[P; 2]>> = h.pattern.lines.iter().try_fold(Vec::new(), |mut all, l| {
                let family = cad_geom::PatternLine { angle: l.angle, base: [l.base_point.x, l.base_point.y], offset: [l.offset.x, l.offset.y], dashes: &l.dash_lengths };
                all.extend(cad_geom::hatch_lines(&bounds, &family, budget.saturating_sub(all.len()), &mut self.hatch_work)?);
                Some(all)
            });
            if let Some(lines) = lines {
                for [a, b] in lines {
                    self.line(vec![a, b], &o, color, None, thin.clone())?;
                }
                return Ok(());
            }
            log!("drawing: a hatch filled lightly, its pattern too dense ({} steps of the patterns left)", self.hatch_work);
        }
        // One area with every boundary, filled even-odd: the islands stay empty.
        let fill = Some(if h.is_solid { 1.0 } else { 0.25 });
        self.area(bounds, &o, color, fill, thin)
    }

    /// A table without its block: the grid of its rows (going down) and columns, and the text of
    /// each cell in its middle.
    // ponytail: merged cells keep their inner lines
    fn table_grid(&mut self, tb: &acadrust::entities::Table, t: &Affine, color: [u8; 3]) -> Result<(), String> {
        let xs: Vec<f64> = std::iter::once(0.0).chain(tb.columns.iter().scan(0.0, |x, c| { *x += c.width; Some(*x) })).collect();
        let ys: Vec<f64> = std::iter::once(0.0).chain(tb.rows.iter().scan(0.0, |y, r| { *y -= r.height; Some(*y) })).collect();
        let (w, h) = (*xs.last().unwrap_or(&0.0), *ys.last().unwrap_or(&0.0));
        for &y in &ys {
            self.line(vec![[0.0, y], [w, y]], t, color, None, Stroke::default())?;
        }
        for &x in &xs {
            self.line(vec![[x, 0.0], [x, h]], t, color, None, Stroke::default())?;
        }
        for (r, row) in tb.rows.iter().enumerate() {
            for (c, cell) in row.cells.iter().enumerate().take(tb.columns.len()) {
                let text = acadrust::entities::mtext_format::parse_mtext(cell.text_value(), true).to_plain_text();
                let size = cell.contents.first().map(|c| c.text_height).filter(|h| *h > 0.0).unwrap_or(row.height * 0.4);
                let at = [(xs[c] + xs[c + 1]) / 2.0, (ys[r] + ys[r + 1]) / 2.0];
                self.text(t, Label { at, height: size, angle: 0.0, text, anchor: (Anchor::Middle, Baseline::Middle), style: String::new() }, color);
            }
        }
        Ok(())
    }

    /// A feature control frame: its rows (^J) with their cells (%%v) in boxes, the GD&T symbols
    /// of the gdt font as their Unicode signs.
    fn tolerance(&mut self, x: &acadrust::entities::Tolerance, t: &Affine, color: [u8; 3]) {
        let h = if x.text_height > 0.0 { x.text_height } else { 2.5 };
        let angle = x.direction.y.atan2(x.direction.x);
        let o = t.then_inner(&Affine::ocs(n3(&x.normal)));
        for (row, line) in x.text.split("^J").enumerate() {
            let text = gdt(line);
            let at = [x.insertion_point.x, x.insertion_point.y - row as f64 * 2.0 * h];
            let frame = crate::cad_svg::text_box(at, h, angle, &text, (Anchor::Start, Baseline::Middle));
            let _ = self.line(vec![frame[0], frame[1], frame[2], frame[3], frame[0]], &o, color, None, Stroke::default());
            self.text(&o, Label { at, height: h, angle, text, anchor: (Anchor::Start, Baseline::Middle), style: String::new() }, color);
        }
    }

    /// A multiline: each of its lines through the vertices, at its distance along the miters.
    fn mline(&mut self, m: &acadrust::entities::MLine, t: &Affine, color: [u8; 3], stroke: Stroke) -> Result<(), String> {
        let lines = m.vertices.iter().map(|v| v.segments.len()).max().unwrap_or(0);
        for k in 0..lines {
            let mut pts: Vec<P> = m
                .vertices
                .iter()
                .filter_map(|v| {
                    let d = *v.segments.get(k)?.parameters.first()?;
                    Some([v.position.x + v.miter.x * d, v.position.y + v.miter.y * d])
                })
                .collect();
            if m.flags.contains(acadrust::entities::MLineFlags::CLOSED)
                && let Some(&first) = pts.first()
            {
                pts.push(first);
            }
            self.line(pts, t, color, None, stroke.clone())?;
        }
        Ok(())
    }

    /// An XLINE or RAY across the box `b` (x0, y0, x1, y1), as far as it reaches.
    fn draw_infinite(&mut self, l: &Infinite, b: [f64; 4]) -> Result<(), String> {
        let len = l.dir[0].hypot(l.dir[1]);
        if len == 0.0 || !len.is_finite() {
            return Ok(());
        }
        let d = [l.dir[0] / len, l.dir[1] / len];
        // Far enough to leave the box from wherever the line starts.
        let reach = (b[2] - b[0]).hypot(b[3] - b[1]) + (l.base[0] - (b[0] + b[2]) / 2.0).hypot(l.base[1] - (b[1] + b[3]) / 2.0);
        let from = if l.ray { 0.0 } else { -reach };
        let pts = vec![[l.base[0] + d[0] * from, l.base[1] + d[1] * from], [l.base[0] + d[0] * reach, l.base[1] + d[1] * reach]];
        let outer = std::mem::replace(&mut self.set, l.set);
        for piece in cad_geom::clip_polyline(&pts, b).into_iter().filter(|p| p.len() >= 2) {
            self.dashes(&l.stroke)?;
            self.put(Item::Line { pts: piece, color: l.color, fill: None, stroke: l.stroke.clone() });
        }
        self.set = outer;
        Ok(())
    }

    /// The XLINEs and RAYs met outside viewports, across the drawing's box (a little larger);
    /// a drawing made only of them gets a box around their points.
    pub(crate) fn finish(&mut self) -> Result<(), String> {
        self.out.pictures_left_out = self.pictures.left_out;
        let lines = std::mem::take(&mut self.infinite);
        if lines.is_empty() {
            return Ok(());
        }
        let b = self.out.bounds().unwrap_or_else(|| {
            let (xs, ys): (Vec<f64>, Vec<f64>) = lines.iter().map(|l| (l.base[0], l.base[1])).unzip();
            let lo = [xs.iter().copied().fold(f64::MAX, f64::min), ys.iter().copied().fold(f64::MAX, f64::min)];
            let hi = [xs.iter().copied().fold(f64::MIN, f64::max), ys.iter().copied().fold(f64::MIN, f64::max)];
            [lo[0], lo[1], hi[0], hi[1]]
        });
        let m = ((b[2] - b[0]).max(b[3] - b[1]) * 0.05).max(1.0);
        let b = [b[0] - m, b[1] - m, b[2] + m, b[3] + m];
        lines.iter().try_for_each(|l| self.draw_infinite(l, b))
    }

    /// Several closed outlines filled as one (a hatch with islands), kept apart in the points by
    /// a `GAP` point, each cut to the viewport inside a layout.
    fn area(&mut self, rings: Vec<Vec<P>>, t: &Affine, color: [u8; 3], fill: Option<f32>, stroke: Stroke) -> Result<(), String> {
        let mut pts: Vec<P> = Vec::new();
        for ring in rings {
            self.out.points += ring.len() + 1;
            let ring: Vec<P> = ring.into_iter().map(|p| t.apply(p)).filter(|p| p[0].is_finite() && p[1].is_finite()).collect();
            let ring = match self.clip {
                Some(b) => cad_geom::clip_polygon(&ring, b),
                None => ring,
            };
            if ring.len() >= 3 {
                if !pts.is_empty() {
                    pts.push(GAP);
                }
                pts.extend(ring);
            }
        }
        self.points_over()?;
        if !pts.is_empty() {
            self.put(Item::Line { pts, color, fill, stroke });
        }
        Ok(())
    }
}

#[cfg(test)]
mod said_tests;

#[cfg(test)]
pub(crate) mod heavy_tests;

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use acadrust::{DwgReader, DxfReader};

    use super::*;

    const DXF: &str = "0\nSECTION\n2\nENTITIES\n0\nLINE\n8\n0\n62\n1\n10\n0\n20\n0\n30\n0\n11\n100\n21\n50\n31\n0\n0\nCIRCLE\n8\n0\n10\n50\n20\n25\n30\n0\n40\n10\n0\nTEXT\n8\n0\n10\n5\n20\n5\n30\n0\n40\n3\n1\nA & B\n0\nENDSEC\n0\nEOF\n";

    /// Audit 6.21: a TEXT with an endless height is left out; the drawing keeps the box of the rest.
    #[test]
    fn audit_6_21_endless_text_height() {
        let dxf = "0\nSECTION\n2\nENTITIES\n0\nLINE\n8\n0\n10\n0\n20\n0\n30\n0\n11\n100\n21\n50\n31\n0\n0\nTEXT\n8\n0\n10\n5\n20\n5\n30\n0\n40\n1e400\n1\nA\n0\nENDSEC\n0\nEOF\n";
        let d = read(dxf.as_bytes(), "x.dxf").unwrap();
        let b = d.bounds().unwrap();
        assert!(b.iter().all(|v| v.is_finite()), "{b:?}");
        assert_eq!(b, [0.0, 0.0, 100.0, 50.0]);
    }

    #[test]
    fn a_minimal_dxf_becomes_an_svg() {
        let d = read(DXF.as_bytes(), "x.DXF").unwrap();
        assert_eq!(d.items.len(), 3);
        // Colour 1 is red, the circle on layer 0 without a layer table is white.
        assert!(matches!(&d.items[0], Item::Line { color: [255, 0, 0], .. }));
        assert!(matches!(&d.items[1], Item::Line { color: WHITE, .. }));
        let svg = d.svg(1000, 1.0).unwrap();
        assert!(svg.starts_with("<svg") && svg.contains("A &amp; B") && svg.contains(r#"width="1000""#));
        assert!(is_cad("a.dwg") && is_cad("b.DXF") && !is_cad("c.dwf"));
        // Without $INSUNITS: unitless; the line goes from 0 to 100 and the circle up to 35.
        assert_eq!(d.unit, None);
        let (w, h) = d.size().unwrap();
        assert!((w - 100.0).abs() < 1.0 && h > 35.0, "{w} {h}");
    }

    /// Every DWG and DXF in `EYECANSEE_CAD_SIZE` (one folder): the size EyeCanSee shows, the
    /// extents AutoCAD stored in the file ($EXTMIN, $EXTMAX) and its unit, to compare.
    #[test]
    #[ignore = "drawings of your own: EYECANSEE_CAD_SIZE"]
    fn cad_size_live() {
        let dir = std::env::var("EYECANSEE_CAD_SIZE").expect("EYECANSEE_CAD_SIZE");
        for f in std::fs::read_dir(dir).unwrap().flatten() {
            let name = f.file_name().to_string_lossy().to_string();
            if !crate::cad_convert::can_convert(&name) {
                continue;
            }
            let bytes = std::fs::read(f.path()).unwrap();
            let doc = if name.to_lowercase().ends_with(".dwg") { DwgReader::from_stream(Cursor::new(&bytes[..])).read().unwrap() } else { DxfReader::from_reader(Cursor::new(bytes.clone())).and_then(|r| r.read()).unwrap() };
            let h = &doc.header;
            let ext = (h.model_space_extents_max.x - h.model_space_extents_min.x, h.model_space_extents_max.y - h.model_space_extents_min.y);
            let d = read(&bytes, &name).unwrap();
            println!("{name}: shown {:?}, AutoCAD extents {ext:?}, INSUNITS {}, drawn {:?}", d.size(), h.insertion_units, d.bounds());
        }
    }

    /// Every drawing under `EYECANSEE_CAD` read and drawn into `EYECANSEE_CAD_OUT` (PNG), with times.
    #[test]
    #[ignore = "drawings of your own: EYECANSEE_CAD"]
    fn cad_live() {
        let (dir, out) = (std::env::var("EYECANSEE_CAD").expect("EYECANSEE_CAD"), std::env::var("EYECANSEE_CAD_OUT").expect("EYECANSEE_CAD_OUT"));
        let mut failed = Vec::new();
        for sub in std::fs::read_dir(&dir).unwrap().flatten().filter(|s| s.path().is_dir()) {
            for f in std::fs::read_dir(sub.path()).unwrap().flatten() {
                let name = f.file_name().to_string_lossy().to_string();
                if !is_cad(&name) {
                    continue;
                }
                let bytes = std::fs::read(f.path()).unwrap();
                let t = std::time::Instant::now();
                let path = f.path().to_string_lossy().to_string();
                let next = |rel: &str| crate::model::sibling_path(&path, rel).and_then(|p| std::fs::read(p).ok());
                match std::panic::catch_unwind(|| read_with(&bytes, &name, &next)) {
                    Ok(Ok(d)) => {
                        let read = t.elapsed();
                        let t = std::time::Instant::now();
                        let img = crate::decode::cad_render(&d, 1600, None);
                        println!("{name}: {} items, read {read:.0?}, drawn {:.0?}", d.items.len(), t.elapsed());
                        img.unwrap().save(format!("{out}/{name}.png")).unwrap();
                    }
                    Ok(Err(e)) => {
                        println!("{name}: ERROR {e}");
                        failed.push(name);
                    }
                    Err(_) => {
                        println!("{name}: PANIC");
                        failed.push(name);
                    }
                }
            }
        }
        assert!(failed.is_empty(), "failed: {failed:?}");
    }

    #[test]
    fn a_part_drawn_larger_keeps_thin_lines() {
        let d = read(DXF.as_bytes(), "x.dxf").unwrap();
        let full = crate::decode::cad_render(&d, 400, None).unwrap();
        // The left half, twice as large: lines still about 1 pixel, not 2.
        let (w, h) = full.dimensions();
        let part = crate::decode::cad_render(&d, 400, Some(([0.0, 0.0, w as f32 / 2.0, h as f32], [w, h * 2]))).unwrap();
        assert_eq!(part.dimensions(), (w, h * 2));
        let red = |img: &image::RgbaImage, x: u32| (0..img.height()).filter(|&y| img.get_pixel(x, y)[0] > 150 && img.get_pixel(x, y)[1] < 100).count();
        // The red line crosses each column once: a few pixels, in both pictures.
        assert!((1..=4).contains(&red(&full, w / 4)) && (1..=4).contains(&red(&part, w / 2)));
    }

    #[test]
    fn damaged_files_are_errors() {
        assert!(read(b"0\nSECTION\n2\nENTITIES\n0\nENDSEC\n0\nEOF\n", "e.dxf").is_err());
        assert!(read(b"AC1032 not really", "x.dwg").is_err());
        assert!(read(&[0u8; 64], "x.dxf").is_err());
    }

    /// E.43: a DWG before R13 is said to be of another version, neither empty nor damaged, in the
    /// viewer, in its thumbnail, as a picture and saved as DXF; its properties are none.
    #[test]
    fn e_43_a_dwg_before_r13_is_of_another_version() {
        use crate::cad_convert::{Refused, Target, convert_checked};
        for version in ["AC1006", "AC1009", "AD1009"] {
            let file = format!("{version} made up, not a drawing");
            let (file, said) = (file.as_bytes(), crate::occt_engine::other_version());
            assert_eq!(read(file, "x.dwg").err().as_ref(), Some(&said), "{version}");
            assert_eq!(read_model(file, "X.DWG", &crate::cad_image::none).err().as_ref(), Some(&said), "{version}");
            assert_eq!(convert_checked(file, "x.dwg", Target::Dxf), Err(Refused::NotRead(said)), "{version}");
            assert!(crate::cad_meta::meta(file, "x.dwg").is_none(), "{version}");
        }
    }

    /// E.43: only the DWG: a DXF of R12 and before opens.
    #[test]
    fn e_43_a_dxf_before_r13_opens() {
        for version in ["AC1009", "AC1006", "AC1003"] {
            let dxf = format!("0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\n{version}\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n0\nLINE\n8\n0\n10\n0\n20\n0\n11\n100\n21\n50\n0\nENDSEC\n0\nEOF\n");
            assert_eq!(read(dxf.as_bytes(), "x.dxf").unwrap().items.len(), 1, "{version}");
        }
    }

    /// A DXF whose model places a block of one hidden line `placed` times (and draws a line), with
    /// `layouts` layouts, each with a window on the model.
    pub(crate) fn placed_with_layouts(placed: u32, layouts: &[&str]) -> Vec<u8> {
        let (rows, cols) = (placed.div_ceil(1000), placed.min(1000));
        let block = "0\nSECTION\n2\nBLOCKS\n0\nBLOCK\n8\n0\n2\nK\n70\n0\n10\n0\n20\n0\n30\n0\n3\nK\n0\nLINE\n8\n0\n60\n1\n10\n0\n20\n0\n30\n0\n11\n1\n21\n1\n31\n0\n0\nENDBLK\n8\n0\n0\nENDSEC\n";
        let dxf = format!("{block}0\nSECTION\n2\nENTITIES\n0\nLINE\n8\n0\n10\n0\n20\n0\n30\n0\n11\n10\n21\n10\n31\n0\n0\nINSERT\n8\n0\n2\nK\n10\n0\n20\n0\n30\n0\n70\n{cols}\n71\n{rows}\n44\n0.01\n45\n0.01\n0\nENDSEC\n0\nEOF\n");
        let mut doc = DxfReader::from_reader(Cursor::new(dxf.into_bytes())).and_then(|r| r.read()).unwrap();
        for name in layouts {
            doc.add_layout(name).unwrap();
            let mut v = acadrust::entities::Viewport::new();
            v.id = 2;
            v.center = Vector3::new(5.0, 5.0, 0.0);
            (v.width, v.height, v.view_height) = (20.0, 20.0, 20.0);
            v.view_center = Vector3::new(5.0, 5.0, 0.0);
            doc.add_entity_to_layout(EntityType::Viewport(Box::new(v)), name).unwrap();
        }
        acadrust::DxfWriter::new(&doc).write_to_vec().unwrap()
    }

    /// Audit 27/11, D.3 (#179): the caps of a drawing went from zero for its model and again for
    /// each layout, and every window on the model placed its blocks again: a file of a few KB with
    /// N layouts did N + 1 times the work, and kept N + 1 drawings. A block placed 999 000 times
    /// (just under `MAX_VISITS`) and three layouts with a window: four million placed, where the
    /// whole file may place twice `MAX_VISITS`. The layouts beyond are left out.
    #[test]
    fn audit_d3_caps_for_the_whole_file() {
        let d = read(&placed_with_layouts(999_000, &["A", "B", "C"]), "a.dxf").unwrap();
        let names: Vec<&str> = d.sheets.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["A"], "the blocks placed again for every layout");
        // Under the cap of the file, every layout is drawn.
        let d = read(&placed_with_layouts(1000, &["A", "B", "C"]), "a.dxf").unwrap();
        assert_eq!(d.sheets.len(), 3);
    }

    /// Audit 6.14: the picture of a drawing (thumbnail, Save as…, Convert and resize) shows its
    /// model space, but every layout was drawn too, each window going over the whole model again.
    #[test]
    fn audit_6_14_no_layouts_for_a_picture() {
        let dxf = placed_with_layouts(10, &["A", "B", "C"]);
        let drawn = || crate::cad_layout::DRAWN.with(|n| n.replace(0));
        drawn();
        crate::decode::decode_full_with(&dxf, "a.dxf", &crate::cad_image::none).unwrap();
        crate::decode::cad_picture(&dxf, "a.dxf", 256).unwrap();
        assert_eq!(drawn(), 0, "layouts drawn for two pictures of the model");
        // The viewer has them.
        assert_eq!(read(&dxf, "a.dxf").unwrap().sheets.len(), 3);
        assert_eq!(drawn(), 3);
    }

    /// Audit 27/11, D.3: every DWG and DXF under `EYECANSEE_CAD` (and its folders), read: whether
    /// it opens, its points, and its layouts with their items, to compare before and after the
    /// caps of the whole file.
    #[test]
    #[ignore = "drawings of your own: EYECANSEE_CAD"]
    fn audit_d3_live() {
        let dir = std::env::var("EYECANSEE_CAD").expect("EYECANSEE_CAD");
        let mut stack = vec![std::path::PathBuf::from(dir)];
        let mut paths = Vec::new();
        while let Some(d) = stack.pop() {
            for f in std::fs::read_dir(&d).unwrap().flatten() {
                let path = f.path();
                if path.is_dir() {
                    stack.push(path);
                } else if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("dwg") || e.eq_ignore_ascii_case("dxf")) {
                    paths.push(path);
                }
            }
        }
        paths.sort();
        for path in paths {
            let r = read(&std::fs::read(&path).unwrap(), &path.to_string_lossy());
            let said = match &r {
                Ok(d) => format!("{} items, {} points, layouts {:?}", d.items.len(), d.points, d.sheets.iter().map(|(n, s)| (n.as_str(), s.items.len())).collect::<Vec<_>>()),
                Err(e) => format!("error {e}"),
            };
            println!("SHEETS {}: {said}", path.display());
            // What the file spent of its caps (twice those of a sheet): the largest share.
            let bytes = std::fs::read(&path).unwrap();
            let lower = path.to_string_lossy().to_lowercase();
            let doc = if lower.ends_with(".dwg") { DwgReader::from_stream(Cursor::new(&bytes[..])).read() } else { DxfReader::from_reader(Cursor::new(bytes.clone())).and_then(|r| r.read()) };
            let Ok(doc) = doc else { continue };
            let (layers, index) = crate::cad_layers::table(&doc);
            let index = std::rc::Rc::new(index);
            let fonts = std::rc::Rc::new(crate::cad_text::fonts(&doc, &crate::cad_image::none));
            let mut d = Drawing::default();
            let mut walk = Walk::new(&doc, &mut d);
            (walk.fonts, walk.index) = (fonts.clone(), index.clone());
            let top = Context { t: Affine::IDENTITY, layer: None, color: WHITE, style: CONTINUOUS, depth: 0, set: 0 };
            if doc.model_space_entities().try_for_each(|e| walk.entity(e, &top)).and_then(|()| walk.finish()).is_err() {
                continue;
            }
            let mut spent = walk.spent();
            crate::cad_layout::sheets(&doc, &crate::cad_image::none, &fonts, (&layers[..], &index), &mut spent, &mut Default::default());
            let share = |used: usize, max: usize| used as f64 / (FILE_TIMES * max) as f64 * 100.0;
            let shares = [("points", share(spent.points, MAX_POINTS)), ("elements", share(spent.met, MAX_POINTS)), ("placed", share(spent.placed, crate::model::MAX_VISITS)), ("hatches", share(spent.hatch, MAX_HATCH_WORK)), ("pens", share(spent.pen, MAX_POINTS))];
            let (what, most) = shares.iter().copied().fold(("", 0.0), |a, b| if b.1 > a.1 { b } else { a });
            println!("SPENT {}: {most:.3}% of the file's caps ({what}), {spent:?}", path.display());
        }
    }

    /// Audit 27/11 (doubt of `5-3d-cad.md`, #180): the steps of the SHX pens the model of every
    /// DWG and DXF under `EYECANSEE_CAD` takes, with its fonts next to it, against `MAX_POINTS`:
    /// when they end, the texts after are not drawn.
    #[test]
    #[ignore = "drawings of your own: EYECANSEE_CAD"]
    fn shx_pen_steps_live() {
        let dir = std::env::var("EYECANSEE_CAD").expect("EYECANSEE_CAD");
        let mut stack = vec![std::path::PathBuf::from(dir)];
        let mut most = 0;
        while let Some(d) = stack.pop() {
            for f in std::fs::read_dir(&d).unwrap().flatten() {
                let path = f.path();
                if path.is_dir() {
                    stack.push(path);
                    continue;
                }
                let name = path.to_string_lossy().to_string();
                let lower = name.to_lowercase();
                let bytes = std::fs::read(&path).unwrap();
                let doc = if lower.ends_with(".dwg") {
                    DwgReader::from_stream(Cursor::new(&bytes[..])).read()
                } else if lower.ends_with(".dxf") {
                    DxfReader::from_reader(Cursor::new(bytes.clone())).and_then(|r| r.read())
                } else {
                    continue;
                };
                let Ok(doc) = doc else { continue };
                let next = |rel: &str| crate::model::sibling_path(&name, rel).and_then(|p| std::fs::read(p).ok());
                let fonts = std::rc::Rc::new(crate::cad_text::fonts(&doc, &next));
                let mut d = Drawing::default();
                let mut walk = Walk::new(&doc, &mut d);
                walk.fonts = fonts;
                let top = Context { t: Affine::IDENTITY, layer: None, color: WHITE, style: CONTINUOUS, depth: 0, set: 0 };
                let r = doc.model_space_entities().try_for_each(|e| walk.entity(e, &top));
                let steps = MAX_POINTS - walk.pen_work;
                most = most.max(steps);
                println!("PEN {name}: {steps} steps ({:.3}% of the cap), {} SHX fonts{}", steps as f64 * 100.0 / MAX_POINTS as f64, walk.fonts.len(), if r.is_err() { ", error" } else { "" });
            }
        }
        println!("PEN most: {most}");
    }

    /// Audit 6.6: one INSERT that repeats a block of one TEXT over the most things placed (a DXF
    /// can say 32767 rows and columns, a DWG 65535). Refused by that cap; here a little over it,
    /// so that without the cap the test fails, not the memory.
    #[test]
    fn audit_6_6_dxf_insert() {
        let block = "0\nSECTION\n2\nBLOCKS\n0\nBLOCK\n8\n0\n2\nK\n70\n0\n10\n0\n20\n0\n30\n0\n3\nK\n0\nTEXT\n8\n0\n10\n0\n20\n0\n30\n0\n40\n1\n1\nA\n0\nENDBLK\n8\n0\n0\nENDSEC\n";
        let dxf = format!("{block}0\nSECTION\n2\nENTITIES\n0\nINSERT\n8\n0\n2\nK\n10\n0\n20\n0\n30\n0\n70\n1001\n71\n1000\n44\n2\n45\n2\n0\nENDSEC\n0\nEOF\n");
        let r = read(dxf.as_bytes(), "a.dxf").map(|d| d.items.len());
        assert_eq!(r, Err(crate::model_limit::too_many(crate::model_limit::DRAWING_PLACED, crate::model::MAX_VISITS)));
    }
}
