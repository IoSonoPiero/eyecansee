//! A picture shown smaller than its pixels, filtered on the graphics card: each point of the
//! screen is the weighted average of the pixels around it (a Lanczos-3 filter, in two passes,
//! rows then columns), at every zoom and while zooming. The halved copies (`mipmap`) alone left
//! the zooms between 50% and 100% to the card's linear filter, which mixes only the 2 × 2 nearest
//! pixels: lines one pixel thin shown at 62% came out as stripes (moiré). The filter starts from
//! the halved copy just larger than the screen, so it never takes more than 17 pixels a pass.
//!
//! Under two thirds of the picture's size the filter is a plain Lanczos-3, as ImageMagick's: a
//! photo fitted to the window keeps all the detail the screen can show. From there to 100% its
//! cut-off goes lower, up to 1.35 times (`width`): the filter is never narrower than 1.5 pixels
//! of the picture, so lines one pixel thin (a screenshot, a drawing) come out an even grey, where
//! a plain one leaves stripes (ImageMagick: a spread of 56 grey levels at 90%, 2 with this). A
//! cut-off 1.35 times lower at every zoom removed the stripes of coarser lines too, but a photo
//! at 24% kept only 75% of its fine detail and looked blurred (17/11). More lobes (5, 8) keep
//! the detail and the even grey, but leave echoes beside the edges of text and cost the card up
//! to twice the time. What is left: lines two pixels thin between 40% and 48% (and coarser ones
//! lower) show stripes, as with any plain Lanczos-3.
//!
//! A picture that has not changed, drawn again at the same place and size, is not filtered
//! again: the result of the last frame is still there (`Memo`).

use std::sync::Mutex;

use eframe::egui::{self, TextureId};
use eframe::egui_wgpu::RenderState;
use eframe::wgpu;

use crate::mipmap::Picture;

/// How much lower than a plain Lanczos-3 the cut-off is at most, close to 100% (see the module's
/// comment).
pub(crate) const BLUR: f32 = 1.35;
/// The filter is never narrower than this, in pixels of the picture.
const NARROWEST: f32 = 1.5;
/// Lobes of the Lanczos filter (the shader has the same number).
const LOBES: f32 = 3.0;

const SHADER: &str = r#"
struct Pass {
    // In the input's pixels: where the first output pixel's footprint starts, and how many input
    // pixels an output pixel covers, along the axis filtered; the filter's width.
    origin: f32,
    step: f32,
    width: f32,
    // 0: along x (rows), 1: along y (columns).
    axis: u32,
    // Added to the other coordinate (the first row read by the rows pass).
    offset: i32,
    // 0: Lanczos, 1: Mitchell (B = C = 1/3).
    kernel: i32,
    // The input's last pixel.
    last: vec2<i32>,
};
struct Passes { rows: Pass, columns: Pass };

@group(0) @binding(0) var input: texture_2d<f32>;
@group(0) @binding(1) var<uniform> passes: Passes;

@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let x = f32((i << 1u) & 2u);
    let y = f32(i & 2u);
    return vec4(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
}

fn sinc(x: f32) -> f32 {
    if abs(x) < 1e-5 {
        return 1.0;
    }
    let a = 3.14159265 * x;
    return sin(a) / a;
}

fn lanczos(t: f32) -> f32 {
    if abs(t) >= 3.0 {
        return 0.0;
    }
    return sinc(t) * sinc(t / 3.0);
}

fn mitchell(t: f32) -> f32 {
    let x = abs(t);
    if x < 1.0 {
        return (7.0 * x * x * x - 12.0 * x * x + 16.0 / 3.0) / 6.0;
    }
    if x < 2.0 {
        return (-7.0 / 3.0 * x * x * x + 12.0 * x * x - 20.0 * x + 32.0 / 3.0) / 6.0;
    }
    return 0.0;
}

fn kernel(t: f32, which: i32) -> f32 {
    if which == 1 {
        return mitchell(t);
    }
    return lanczos(t);
}

fn filtered(at: vec4<f32>, p: Pass) -> vec4<f32> {
    let px = vec2<i32>(at.xy);
    var along = px.x;
    var across = px.y;
    if p.axis == 1u {
        along = px.y;
        across = px.x;
    }
    across = across + p.offset;
    let centre = p.origin + (f32(along) + 0.5) * p.step;
    // As far as the filter is not zero: Lanczos' three lobes, Mitchell's two.
    let reach = select(3.0, 2.0, p.kernel == 1) * p.width;
    let first = i32(floor(centre - reach));
    let end = i32(ceil(centre + reach));
    var sum = vec4(0.0);
    var total = 0.0;
    for (var j = first; j <= end; j = j + 1) {
        let w = kernel((f32(j) + 0.5 - centre) / p.width, p.kernel);
        var c = vec2(j, across);
        if p.axis == 1u {
            c = vec2(across, j);
        }
        sum = sum + textureLoad(input, clamp(c, vec2(0), p.last), 0) * w;
        total = total + w;
    }
    return sum / total;
}

@fragment fn rows(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    return filtered(at, passes.rows);
}

// Premultiplied: no colour beyond its alpha, nothing beyond 0 and 1 (the filter's lobes).
@fragment fn columns(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    let c = clamp(filtered(at, passes.columns), vec4(0.0), vec4(1.0));
    return vec4(min(c.rgb, vec3(c.a)), c.a);
}
"#;

/// The Lanczos filter at `t` filter widths from the centre: the shader's `lanczos`, for the tests.
#[cfg(test)]
fn lanczos(t: f32) -> f32 {
    let sinc = |x: f32| if x.abs() < 1e-5 { 1.0 } else { (std::f32::consts::PI * x).sin() / (std::f32::consts::PI * x) };
    if t.abs() >= LOBES { 0.0 } else { sinc(t) * sinc(t / LOBES) }
}

/// The Mitchell filter (B = C = 1/3): the shader's `mitchell`, for the tests.
#[cfg(test)]
fn mitchell_at(t: f32) -> f32 {
    let x = t.abs();
    if x < 1.0 {
        (7.0 * x * x * x - 12.0 * x * x + 16.0 / 3.0) / 6.0
    } else if x < 2.0 {
        (-7.0 / 3.0 * x * x * x + 12.0 * x * x - 20.0 * x + 32.0 / 3.0) / 6.0
    } else {
        0.0
    }
}

/// The filter's width, in input pixels, for `step` input pixels per output pixel: the step, but
/// never under `NARROWEST` (nor over `BLUR` steps).
pub(crate) fn width(step: f32) -> f32 {
    let step = step.max(1.0);
    step.max(NARROWEST.min(step * BLUR))
}

/// One output pixel along an axis, as the shader makes it: `get(j)` the input pixel `j` (the
/// edges repeated), the footprint starting at `origin` and `step` wide per pixel.
#[cfg(test)]
fn filtered(get: impl Fn(i64) -> f32, last: i64, origin: f32, step: f32, at: usize, mitchell: bool) -> f32 {
    let w = if mitchell { step.max(1.0) } else { width(step) };
    let centre = origin + (at as f32 + 0.5) * step;
    let reach = LOBES * w;
    let (mut sum, mut total) = (0.0, 0.0);
    for j in (centre - reach).floor() as i64..=(centre + reach).ceil() as i64 {
        let t = (j as f32 + 0.5 - centre) / w;
        let k = if mitchell { mitchell_at(t) } else { lanczos(t) };
        sum += get(j.clamp(0, last)) * k;
        total += k;
    }
    sum / total
}

/// A grey picture (`size`, row by row) made `out` pixels, from all of it: rows, then columns, as on
/// the graphics card (the result clamped to 0-255).
#[cfg(test)]
fn resample(grey: &[f32], size: [usize; 2], out: [usize; 2]) -> Vec<f32> {
    resample_with(grey, size, out, false)
}

/// `resample` with Lanczos or Mitchell.
#[cfg(test)]
fn resample_with(grey: &[f32], size: [usize; 2], out: [usize; 2], mitchell: bool) -> Vec<f32> {
    let [w, h] = size;
    let (sx, sy) = (w as f32 / out[0] as f32, h as f32 / out[1] as f32);
    let mut mid = vec![0.0; out[0] * h];
    for y in 0..h {
        for x in 0..out[0] {
            mid[y * out[0] + x] = filtered(|j| grey[y * w + j as usize], w as i64 - 1, 0.0, sx, x, mitchell);
        }
    }
    let mut v = vec![0.0; out[0] * out[1]];
    for y in 0..out[1] {
        for x in 0..out[0] {
            v[y * out[0] + x] = filtered(|j| mid[j as usize * out[0] + x], h as i64 - 1, 0.0, sy, y, mitchell).clamp(0.0, 255.0);
        }
    }
    v
}

/// The rows of a picture `height` high that the columns pass reads, for a part that starts at
/// `y0` and is `span` high, with the filter reaching `reach` rows beyond: the first and how
/// many. Only rows of the picture: beyond its edges the columns pass repeats the first and the
/// last, as the rows pass would have (counted too, a picture as high as the card allows had
/// more rows than a texture can be, and was left to the halved copies).
fn rows_read(y0: f32, span: f32, reach: f32, height: u32) -> (i32, u32) {
    let first = ((y0 - reach).floor() as i32).max(0);
    let end = ((y0 + span + reach).ceil() as i32).min(height as i32);
    (first, (end - first).max(1) as u32)
}

/// One pass of the filter, as the shader's `Pass` takes it (its width and kernel apart).
#[derive(Debug, Clone, Copy, PartialEq)]
struct PassAt {
    /// In the input's pixels: where the first output pixel's footprint starts, and how many
    /// input pixels an output pixel covers, along the axis filtered.
    origin: f32,
    step: f32,
    /// 0: along x (rows), 1: along y (columns).
    axis: u32,
    /// Added to the other coordinate (the first row read by the rows pass).
    offset: i32,
    /// The input's last pixel.
    last: [i32; 2],
}

impl PassAt {
    /// The shader's `Pass`, byte by byte.
    fn bytes(&self, mitchell: bool) -> Vec<u8> {
        let mut b = Vec::with_capacity(32);
        for v in [self.origin, self.step, filter_width(self.step, mitchell)] {
            b.extend(v.to_le_bytes());
        }
        for v in [self.axis as i32, self.offset, mitchell as i32, self.last[0], self.last[1]] {
            b.extend(v.to_le_bytes());
        }
        b
    }
}

/// Where the two passes read: how many rows of the picture the rows pass reads (`rows_read`;
/// the first is its `offset`), and each pass.
#[derive(Debug, PartialEq)]
struct Plan {
    rows: u32,
    passes: [PassAt; 2],
}

/// The filter's width for `step` input pixels per output pixel: Mitchell at its own width, the
/// wider one is Lanczos' (see the module's comment).
fn filter_width(step: f32, mitchell: bool) -> f32 {
    if mitchell { step.max(1.0) } else { width(step) }
}

/// The two passes for the part `uv` (0 to 1) of a texture `size` made `out` pixels: no graphics
/// card, so that it can be tested.
fn plan(size: [u32; 2], uv: egui::Rect, out: [u32; 2], mitchell: bool) -> Plan {
    let (w, h) = (size[0] as f32, size[1] as f32);
    let (x0, y0) = (uv.min.x * w, uv.min.y * h);
    let (sx, sy) = (uv.width() * w / out[0] as f32, uv.height() * h / out[1] as f32);
    // The rows the columns pass reads: the footprint and the filter's reach.
    let reach = LOBES * filter_width(sy, mitchell);
    let (first, rows) = rows_read(y0, uv.height() * h, reach, size[1]);
    let rows_pass = PassAt { origin: x0, step: sx, axis: 0, offset: first, last: [w as i32 - 1, h as i32 - 1] };
    let columns_pass = PassAt { origin: y0 - first as f32, step: sy, axis: 1, offset: 0, last: [out[0] as i32 - 1, rows as i32 - 1] };
    Plan { rows, passes: [rows_pass, columns_pass] }
}

/// The two passes' pictures of one picture drawn this frame, kept from frame to frame and grown
/// when needed.
struct Slot {
    mid: (wgpu::Texture, wgpu::TextureView),
    out: (wgpu::Texture, wgpu::TextureView),
    id: TextureId,
    uniforms: wgpu::Buffer,
    used: bool,
    memo: Memo,
    /// Frames in a row it could have been made smaller (`slot_size`, `SETTLE`).
    small: u32,
}

/// What a result depends on: the texture read and how many times the picture changed (its
/// version), the part (its bits), the size, the filter.
type Key = (TextureId, u64, [u32; 4], [u32; 2], bool);

/// What a slot's result holds, to tell whether it must be made again.
#[derive(Default)]
struct Memo {
    /// What the result was made from, with the version the card held then.
    key: Option<Key>,
}

/// What to do with a slot's result.
#[derive(Debug, PartialEq)]
enum Ask {
    /// Still good: nothing to filter.
    Kept,
    /// To make, and to keep.
    Make,
    /// Still good for the picture the card holds, which is behind the latest: nothing to filter,
    /// and the frame is drawn again.
    Waits,
    /// To make of the picture the card holds, which is behind the latest: the frame is drawn again.
    Again,
    /// The card holds a picture of another size: nothing filtered, the picture drawn as it is, and
    /// the frame drawn again.
    Plain,
}

impl Memo {
    /// For a result that depends on `key`, `on_card` the version of the picture the card holds
    /// (`Picture::on_card`). A picture put in the place of another (`Picture::set`: the next frame
    /// of an animation, another page) reaches the card only at the end of the frame, after this is
    /// asked: what that frame shows is still the picture before, and the frame is drawn again
    /// (also the second pass, when egui draws one in two). The picture before is filtered then
    /// only if the result does not hold it already (audit 4.9: it was filtered again at every
    /// frame of an animation).
    fn ask(&mut self, key: Key, on_card: u64) -> Ask {
        let held = (key.0, on_card, key.2, key.3, key.4);
        let kept = self.key == Some(held);
        self.key = Some(held);
        match (kept, key.1 == on_card) {
            (true, true) => Ask::Kept,
            (false, true) => Ask::Make,
            (true, false) => Ask::Waits,
            (false, false) => Ask::Again,
        }
    }

    /// `ask`, for a picture now `size` pixels whose texture on the card is `card` pixels. Another
    /// page of another size put in its place this frame is a new texture on the card only at the
    /// end of the frame: the one before, filtered, came out stretched into the place laid out for
    /// the new one (a tall page shown wide, P3 of 4/12). Then nothing is filtered and the result is
    /// left as it is: the picture is drawn as it is (egui gives it to the card before drawing), and
    /// filtered at the next frame.
    fn ask_sized(&mut self, key: Key, on_card: u64, card: [usize; 2], size: [usize; 2]) -> Ask {
        if card != size {
            return Ask::Plain;
        }
        self.ask(key, on_card)
    }
}

struct Smoother {
    rs: RenderState,
    /// To ask for another frame.
    ctx: egui::Context,
    filter: Filter,
    slots: Vec<Slot>,
    next: usize,
}

static SMOOTHER: Mutex<Option<Smoother>> = Mutex::new(None);

const MID: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const OUT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
/// Sizes of the passes' pictures rounded up to this, so that zooming does not make new ones at
/// every frame.
const GRAIN: u32 = 256;
/// Bytes of the shader's `Passes`: the numbers of both.
const NUMBERS: u64 = 64;

/// The two passes on the graphics card, without egui. The numbers of both are in one buffer, each
/// entry point reads its own, and its offset is dynamic (always 0) so that on DirectX 12 wgpu gives
/// its address and not a descriptor: with a buffer and a descriptor for each pass, Windows 10's
/// software DirectX 12 ran the first pass with the numbers of the second.
struct Filter {
    layout: wgpu::BindGroupLayout,
    rows: wgpu::RenderPipeline,
    columns: wgpu::RenderPipeline,
}

/// One picture to filter (`Filter::passes`).
struct Work<'a> {
    source: &'a wgpu::TextureView,
    /// Between the passes, at least `out[0]` × the plan's rows, and the result, at least `out`.
    mid: &'a wgpu::TextureView,
    result: &'a wgpu::TextureView,
    uniforms: &'a wgpu::Buffer,
    plan: &'a Plan,
    out: [u32; 2],
    mitchell: bool,
}

impl Filter {
    fn new(device: &wgpu::Device) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("smooth"), source: wgpu::ShaderSource::Wgsl(SHADER.into()) });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("smooth"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: true, min_binding_size: std::num::NonZeroU64::new(NUMBERS) },
                    count: None,
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("smooth"), bind_group_layouts: &[Some(&layout)], immediate_size: 0 });
        let pipeline = |entry: &str, format| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("smooth"),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState { module: &module, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                fragment: Some(wgpu::FragmentState { module: &module, entry_point: Some(entry), compilation_options: Default::default(), targets: &[Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL })] }),
                multiview_mask: None,
                cache: None,
            })
        };
        let (rows, columns) = (pipeline("rows", MID), pipeline("columns", OUT));
        Filter { layout, rows, columns }
    }

    /// What the passes of one picture read their numbers from.
    fn uniforms(device: &wgpu::Device) -> wgpu::Buffer {
        device.create_buffer(&wgpu::BufferDescriptor { label: Some("smooth"), size: NUMBERS, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false })
    }

    /// The two passes of one picture, put in `encoder`.
    fn passes(&self, device: &wgpu::Device, queue: &wgpu::Queue, encoder: &mut wgpu::CommandEncoder, w: &Work) {
        queue.write_buffer(w.uniforms, 0, &w.plan.passes.map(|p| p.bytes(w.mitchell)).concat());
        let bind = |view: &wgpu::TextureView| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("smooth"),
                layout: &self.layout,
                entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(view) }, wgpu::BindGroupEntry { binding: 1, resource: w.uniforms.as_entire_binding() }],
            })
        };
        let (first_bind, second_bind) = (bind(w.source), bind(w.mid));
        for (view, pipeline, group, size) in [(w.mid, &self.rows, &first_bind, [w.out[0], w.plan.rows]), (w.result, &self.columns, &second_bind, w.out)] {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("smooth"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_viewport(0.0, 0.0, size[0] as f32, size[1] as f32, 0.0, 1.0);
            pass.set_scissor_rect(0, 0, size[0], size[1]);
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, group, &[0]);
            pass.draw(0..3, 0..1);
        }
    }
}

/// With eframe's graphics card, at the start.
pub(crate) fn init(rs: &RenderState, ctx: &egui::Context) {
    *SMOOTHER.lock().unwrap() = Some(Smoother { rs: rs.clone(), ctx: ctx.clone(), filter: Filter::new(&rs.device), slots: Vec::new(), next: 0 });
}

/// At the start of each frame: the pictures of the frame before not drawn again are let go.
pub(crate) fn new_frame() {
    let mut guard = SMOOTHER.lock().unwrap();
    let Some(s) = guard.as_mut() else { return };
    let used = s.slots.iter().take_while(|slot| slot.used).count();
    for slot in s.slots.drain(used..) {
        s.rs.renderer.write().free_texture(&slot.id);
    }
    s.slots.iter_mut().for_each(|slot| slot.used = false);
    s.next = 0;
}

/// The part `uv` (0 to 1, the picture's own orientation) of `pic` made `out` pixels by the filter,
/// for a picture shown at `scale` screen pixels per pixel (below 1). The texture to draw and the
/// part of it that holds the result (0 to 1). `None` without the graphics card, or while the
/// picture is not on it yet (its first frame, or the frame it took the place of one of another
/// size: `Ask::Plain`).
pub(crate) fn resampled(pic: &Picture, scale: f32, uv: egui::Rect, out: [u32; 2]) -> Option<(TextureId, egui::Vec2)> {
    let mut guard = SMOOTHER.lock().unwrap();
    let s = guard.as_mut()?;
    let max = s.rs.device.limits().max_texture_dimension_2d;
    if out[0] == 0 || out[1] == 0 || out[0] > max || out[1] > max {
        return None;
    }
    let filter = crate::mipmap::filter();
    let mitchell = filter == crate::settings::SmoothFilter::Mitchell;
    let source: &egui::TextureHandle = if filter == crate::settings::SmoothFilter::Halves { pic.texture_at(scale) } else { pic };
    let texture = s.rs.renderer.read().texture(&source.id())?.texture.clone()?;
    let plan = plan([texture.width(), texture.height()], uv, out, mitchell);
    if plan.rows > max {
        return None;
    }
    let slot = s.slot([out[0], plan.rows], out);
    let key: Key = (source.id(), pic.version(), [uv.min.x, uv.min.y, uv.max.x, uv.max.y].map(f32::to_bits), out, mitchell);
    let extent = |o: &wgpu::Texture| egui::vec2(out[0] as f32 / o.width() as f32, out[1] as f32 / o.height() as f32);
    let ask = s.slots[slot].memo.ask_sized(key, pic.on_card(s.ctx.cumulative_frame_nr()), [texture.width(), texture.height()].map(|v| v as usize), source.resolution());
    if matches!(ask, Ask::Waits | Ask::Again | Ask::Plain) {
        s.ctx.request_repaint();
    }
    if matches!(ask, Ask::Kept | Ask::Waits | Ask::Plain) {
        return (ask != Ask::Plain).then(|| (s.slots[slot].id, extent(&s.slots[slot].out.0)));
    }
    let s = guard.as_mut()?;
    let slot = &s.slots[slot];
    let source_view = texture.create_view(&Default::default());
    let mut encoder = s.rs.device.create_command_encoder(&Default::default());
    let work = Work { source: &source_view, mid: &slot.mid.1, result: &slot.out.1, uniforms: &slot.uniforms, plan: &plan, out, mitchell };
    s.filter.passes(&s.rs.device, &s.rs.queue, &mut encoder, &work);
    s.rs.queue.submit([encoder.finish()]);
    Some((slot.id, extent(&slot.out.0)))
}

/// Frames in a row a slot is asked for less than half of it on a side before it is made again
/// smaller: a zoom dragged down and up again, a portrait among landscapes, do not make it again.
const SETTLE: u32 = 30;

/// The new size of one of a slot's pictures, `old` its size (`None`: none yet) and `size` the size
/// asked, in steps of `GRAIN`, never beyond `max`: `None` while it holds it; grown to hold it;
/// with `smaller`, on a side asked less than half, as asked (audit 4.10: it only grew, and the
/// largest picture of the session stayed, 80 MB for a photo of 8192 × 5462 fitted to 1920 × 1080).
fn slot_size(old: Option<[u32; 2]>, size: [u32; 2], max: u32, smaller: bool) -> Option<[u32; 2]> {
    let had = old.unwrap_or([0, 0]);
    let new = std::array::from_fn(|k| if smaller && size[k].saturating_mul(2) < had[k] { size[k] } else { size[k].max(had[k]) }.div_ceil(GRAIN).saturating_mul(GRAIN).min(max));
    (old != Some(new)).then_some(new)
}

/// How many frames in a row a slot could have been smaller, `before` until the last one, `could`
/// at this one; at `SETTLE` it is made smaller.
fn small_frames(before: u32, could: bool) -> u32 {
    if could { before.saturating_add(1) } else { 0 }
}

impl Smoother {
    /// The next slot of this frame, large enough for the two passes.
    fn slot(&mut self, mid: [u32; 2], out: [u32; 2]) -> usize {
        let i = self.next;
        self.next += 1;
        let max = self.rs.device.limits().max_texture_dimension_2d;
        let had = |t: &wgpu::Texture| [t.width(), t.height()];
        let old = self.slots.get(i).map(|s| (had(&s.mid.0), had(&s.out.0)));
        let could = |o: Option<[u32; 2]>, size| slot_size(o, size, max, true) != slot_size(o, size, max, false);
        let small = self.slots.get(i).map_or(0, |s| small_frames(s.small, could(old.map(|o| o.0), mid) || could(old.map(|o| o.1), out)));
        let smaller = small >= SETTLE;
        let (new_mid, new_out) = (slot_size(old.map(|o| o.0), mid, max, smaller), slot_size(old.map(|o| o.1), out, max, smaller));
        match (old, new_mid, new_out) {
            (Some(_), None, None) => self.slots[i].small = small,
            _ => {
                let make = |size: [u32; 2], format| {
                    let t = self.rs.device.create_texture(&wgpu::TextureDescriptor {
                        label: Some("smooth"),
                        size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
                        mip_level_count: 1,
                        sample_count: 1,
                        dimension: wgpu::TextureDimension::D2,
                        format,
                        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                        view_formats: &[],
                    });
                    let v = t.create_view(&Default::default());
                    (t, v)
                };
                let mid = make(new_mid.or(old.map(|o| o.0)).unwrap_or(mid), MID);
                let out = make(new_out.or(old.map(|o| o.1)).unwrap_or(out), OUT);
                let old = self.slots.get(i);
                let mut renderer = self.rs.renderer.write();
                let id = match old {
                    Some(s) => {
                        renderer.update_egui_texture_from_wgpu_texture(&self.rs.device, &out.1, wgpu::FilterMode::Linear, s.id);
                        s.id
                    }
                    None => renderer.register_native_texture(&self.rs.device, &out.1, wgpu::FilterMode::Linear),
                };
                drop(renderer);
                let slot = Slot { mid, out, id, uniforms: Filter::uniforms(&self.rs.device), used: true, memo: Memo::default(), small: 0 };
                if i < self.slots.len() {
                    self.slots[i] = slot;
                } else {
                    self.slots.push(slot);
                }
            }
        }
        self.slots[i].used = true;
        i
    }
}

#[cfg(test)]
mod live;

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    /// The kernel: 1 at the centre, 0 at the whole numbers and from 3 on.
    #[test]
    fn lanczos_is_one_at_the_centre_and_zero_beyond() {
        assert_eq!(lanczos(0.0), 1.0);
        assert!(lanczos(1.0).abs() < 1e-6 && lanczos(2.0).abs() < 1e-6);
        assert_eq!(lanczos(3.0), 0.0);
        assert!(lanczos(1.5) < 0.0);
    }

    /// `size` pixels, white where `white(x, y)`, black elsewhere, as grey levels.
    fn pattern(size: [usize; 2], white: impl Fn(usize, usize) -> bool) -> Vec<f32> {
        (0..size[0] * size[1]).map(|i| if white(i % size[0], i / size[0]) { 255.0 } else { 0.0 }).collect()
    }

    /// As the viewer draws a picture of `size` on `out` pixels: from the halved copy `level`
    /// chooses, filtered.
    fn shown(grey: &[f32], size: [usize; 2], out: [usize; 2]) -> Vec<f32> {
        let pixels = grey.iter().map(|g| eframe::egui::Color32::from_gray(*g as u8)).collect();
        let img = eframe::egui::ColorImage::new(size, pixels);
        let copies = crate::mipmap::halves(&img, 1);
        match crate::mipmap::level(out[0] as f32 / size[0] as f32, copies.len()) {
            0 => resample(grey, size, out),
            l => {
                let c = &copies[l - 1];
                resample(&c.pixels().iter().map(|p| p.r() as f32).collect::<Vec<_>>(), c.resolution(), out)
            }
        }
    }

    /// The highest and lowest grey inside, away from the edges.
    fn spread(v: &[f32], out: [usize; 2]) -> f32 {
        let inside: Vec<f32> = (0..v.len()).filter(|i| (8..out[0] - 8).contains(&(i % out[0])) && (8..out[1] - 8).contains(&(i / out[0]))).map(|i| v[i]).collect();
        inside.iter().copied().fold(f32::MIN, f32::max) - inside.iter().copied().fold(f32::MAX, f32::min)
    }

    /// Lines one pixel thin (as `magick -size 3000x2000 xc: -fx 'i%2'`) and a chessboard shown at
    /// 62%, 75% and 90%, and at 40% and 20% from the halved copies: an even grey, within 6 levels
    /// of 255. The halved copies alone (drawn by the card's linear filter) left stripes there.
    #[test]
    fn thin_lines_and_chessboard_between_50_and_100_are_grey() {
        let size = [600, 400];
        let lines = pattern(size, |x, _| x % 2 == 1);
        let chess = pattern(size, |x, y| (x + y) % 2 == 1);
        for (name, img) in [("lines", &lines), ("chessboard", &chess)] {
            for percent in [62, 75, 90, 40, 20] {
                let out = [size[0] * percent / 100, size[1] * percent / 100];
                let s = spread(&shown(img, size, out), out);
                assert!(s <= 6.0, "{name} at {percent}%: grey from one point to the next differs by {s}");
            }
        }
    }

    /// Rings closer and closer from the centre (a zone plate, as `anelli.png`) shown at 25%, with the
    /// three filters of Options > Appearance. Where the rings are finer than the screen's pixels the right
    /// result is an even grey: what is left there are false rings. From the whole picture they are
    /// fewer than from the halved copies; the real rings near the centre stay with all three.
    #[test]
    fn zone_plate_at_a_quarter_with_the_three_filters() {
        let (size, out) = ([1200, 800], [300, 200]);
        // Local frequency k·r/π cycles a pixel: 0.45 at the corners, under the picture's own limit.
        let rmax = ((600.0f32).powi(2) + 400.0f32.powi(2)).sqrt();
        let k = 0.45 * std::f32::consts::PI / rmax;
        let grey: Vec<f32> = (0..size[0] * size[1])
            .map(|i| {
                let (x, y) = ((i % size[0]) as f32 + 0.5 - 600.0, (i / size[0]) as f32 + 0.5 - 400.0);
                127.5 + 127.5 * (k * (x * x + y * y)).cos()
            })
            .collect();
        // Beyond r = 300 the rings are finer than 0.19 cycles a pixel, over the 0.125 a quarter shows.
        let rms = |v: &[f32], far: bool| {
            let pick: Vec<f32> = (0..v.len())
                .filter(|i| {
                    let (x, y) = ((i % out[0]) as f32 * 4.0 + 2.0 - 600.0, (i / out[0]) as f32 * 4.0 + 2.0 - 400.0);
                    let r = (x * x + y * y).sqrt();
                    if far { r > 300.0 && (8..out[0] - 8).contains(&(i % out[0])) && (8..out[1] - 8).contains(&(i / out[0])) } else { r < 60.0 }
                })
                .map(|i| v[i] - 127.5)
                .collect();
            (pick.iter().map(|d| d * d).sum::<f32>() / pick.len() as f32).sqrt()
        };
        let halves = shown(&grey, size, out);
        let whole = resample_with(&grey, size, out, false);
        let mitchell = resample_with(&grey, size, out, true);
        let (fh, fw, fm) = (rms(&halves, true), rms(&whole, true), rms(&mitchell, true));
        let (ch, cw, cm) = (rms(&halves, false), rms(&whole, false), rms(&mitchell, false));
        eprintln!("false rings (rms grey levels): halves {fh:.2}, whole {fw:.2}, Mitchell {fm:.2}; real rings at the centre: {ch:.1}, {cw:.1}, {cm:.1}");
        assert!(fw < fh && fm < fh, "from the whole picture fewer false rings: {fh} {fw} {fm}");
        assert!(ch > 40.0 && cw > 40.0 && cm > 40.0, "the real rings stay: {ch} {cw} {cm}");
    }

    /// The width: a plain Lanczos-3 under two thirds, 1.35 times wider close to 100%, never under
    /// 1.5 pixels of the picture in between.
    #[test]
    fn plain_under_two_thirds_wider_towards_100() {
        for step in [1.5, 2.0, 4.2, 12.0] {
            assert_eq!(width(step), step);
        }
        assert_eq!(width(1.25), 1.5);
        assert!((width(1.0 / 0.9) - 1.5).abs() < 1e-6 && (width(1.01) - 1.01 * BLUR).abs() < 1e-6);
    }

    /// A photo's fine detail stays: waves 14 pixels long shown at 25% (0.57 of the finest the
    /// screen can show) keep nearly all their height; a cut-off 1.35 times lower kept 82%.
    #[test]
    fn fine_detail_that_the_screen_can_show_stays() {
        let (size, out) = ([1600, 160], [400, 40]);
        let grey: Vec<f32> = (0..size[0] * size[1]).map(|i| 127.5 + 100.0 * (std::f32::consts::TAU * (i % size[0]) as f32 / 14.0).sin()).collect();
        let kept = spread(&resample(&grey, size, out), out) / 200.0;
        eprintln!("waves 14 pixels long at 25%: {:.0}% of their height", kept * 100.0);
        assert!(kept > 0.9, "{kept}");
    }

    /// A result is kept while what it was made from is the same; a picture that has just changed
    /// is not on the card yet: the result of the one before is not taken for it, and it is made at
    /// the next frame, then kept.
    #[test]
    fn a_result_is_kept_but_not_of_a_picture_just_changed() {
        let key = |version: u64, zoom: u32| -> Key { (TextureId::Managed(7), version, [0, 0, zoom, zoom], [100, 80], false) };
        let mut memo = Memo::default();
        // A picture on the card: made once.
        assert_eq!([memo.ask(key(0, 1), 0), memo.ask(key(0, 1), 0)], [Ask::Make, Ask::Kept]);
        // Another zoom of the same picture: made once.
        assert_eq!([memo.ask(key(0, 2), 0), memo.ask(key(0, 2), 0)], [Ask::Make, Ask::Kept]);
        // The next frame of an animation, while the card holds the one before: what is kept is
        // that one, and the frame is drawn again; at the next frame the new one is made.
        assert_eq!([memo.ask(key(1, 2), 0), memo.ask(key(1, 2), 1), memo.ask(key(1, 2), 1)], [Ask::Waits, Ask::Make, Ask::Kept]);
        // A frame drawn in two passes: the second is still before the picture reaches the card.
        assert_eq!([memo.ask(key(2, 2), 1), memo.ask(key(2, 2), 1), memo.ask(key(2, 2), 2), memo.ask(key(2, 2), 2)], [Ask::Waits, Ask::Waits, Ask::Make, Ask::Kept]);
        // Put in with another zoom: the one before made at that zoom, then the new one.
        assert_eq!([memo.ask(key(3, 3), 2), memo.ask(key(3, 3), 3)], [Ask::Again, Ask::Make]);
        // One at every frame: the result is never taken for one two behind.
        assert_eq!([memo.ask(key(4, 3), 3), memo.ask(key(5, 3), 4), memo.ask(key(6, 3), 5), memo.ask(key(6, 3), 6)], [Ask::Waits, Ask::Again, Ask::Again, Ask::Make]);
    }

    /// One frame of `play`: whether the next picture is put in the place of the one shown before
    /// the frame is drawn (`frames_tick`), how many passes egui draws it in, and the zoom.
    struct Frame {
        set: bool,
        passes: usize,
        zoom: u32,
    }

    /// What one pass of a frame asks of its slot, for `pic` at `zoom`, the card holding a texture
    /// of `card` pixels.
    fn ask(memo: &mut Memo, pic: &Picture, zoom: u32, frame: u64, card: [usize; 2]) -> Ask {
        memo.ask_sized((pic.id(), pic.version(), [0, 0, zoom, zoom], [100, 80], false), pic.on_card(frame), card, pic.resolution())
    }

    /// Whether the pass asked for the frame to be drawn again.
    fn again(a: &Ask) -> bool {
        matches!(a, Ask::Again | Ask::Waits | Ask::Plain)
    }

    /// Draws `frames` of an animation (frames of egui, a picture put in at the frame 0) with one
    /// slot, and checks each frame: it shows what the card holds at that frame (the picture of the
    /// frame before, as a picture put in reaches the card at the end of its frame) at its zoom, as
    /// a result made at that frame would; one that shows a picture behind the latest asks to be
    /// drawn again.
    fn play(frames: &[Frame]) -> Played {
        play_sized(frames, |_| [64, 32])
    }

    /// `play` with the picture of each version `size(version)` pixels (the pages of a TIFF), and
    /// one more check: no frame shows a picture in the place of one of another size (stretched).
    fn play_sized(frames: &[Frame], size: impl Fn(u64) -> [usize; 2]) -> Played {
        let ctx = egui::Context::default();
        let image = |v: u64| {
            let [w, h] = size(v);
            Arc::new(egui::ColorImage::new([w, h], vec![egui::Color32::from_gray(v as u8); w * h]))
        };
        let mut pic = None;
        ctx.run_ui(egui::RawInput::default(), |ui| pic = Some(Picture::now(ui.ctx(), "frame", (*image(0)).clone(), 64))).textures_delta.clear();
        let mut pic = pic.unwrap();
        let (mut memo, mut held, mut filtered, mut changes, mut shown_before) = (Memo::default(), None, 0, 0, None);
        let (mut drawn_again, mut missed, mut stretched) = ([0, 0], 0, 0);
        for (f, frame) in frames.iter().enumerate() {
            let card = pic.version();
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                let at = ui.ctx().cumulative_frame_nr();
                if frame.set {
                    pic.set(ui.ctx(), image(pic.version() + 1));
                }
                let mut asked_again = false;
                for pass in 0..frame.passes {
                    let a = ask(&mut memo, &pic, frame.zoom, at, size(card));
                    if matches!(a, Ask::Make | Ask::Again) {
                        held = Some((card, frame.zoom));
                        filtered += 1;
                    }
                    // Not filtered, the picture of now drawn as it is (egui gives it to the card
                    // before drawing); otherwise the slot's result.
                    let shown = if a == Ask::Plain { pic.version() } else { card };
                    if a != Ask::Plain {
                        assert_eq!(held, Some((card, frame.zoom)), "frame {f}, pass {pass}: what the card holds, at its zoom");
                    }
                    // Drawn where the picture of now goes, the place laid out with its size.
                    stretched += usize::from(size(shown) != pic.resolution());
                    asked_again |= again(&a);
                }
                let behind = card != pic.version();
                drawn_again[usize::from(behind)] += usize::from(asked_again);
                missed += usize::from(behind && !asked_again);
            });
            out.textures_delta.clear();
            changes += usize::from(shown_before != held);
            shown_before = held;
        }
        assert_eq!(missed, 0, "frames behind the latest not drawn again");
        assert_eq!(stretched, 0, "passes showing a picture in the place of one of another size");
        Played { filtered, changes, again: drawn_again[1], needless: drawn_again[0] }
    }

    /// What `play` counted.
    #[derive(Debug)]
    struct Played {
        /// Times the slot was filtered.
        filtered: usize,
        /// Times what the slot shows changed: the fewest filters that show the same.
        changes: usize,
        /// Frames drawn again, showing a picture behind the latest.
        again: usize,
        /// Frames drawn again that already showed the latest.
        needless: usize,
    }

    /// Audit 4.9 (R4): each picture of an animation is filtered once. A picture put in place of
    /// the one shown reaches the card only at the end of that frame: what the frame filtered then
    /// was the picture before, the one the slot already held; so each picture was filtered twice
    /// (and the first one, already on the card, was asked to be drawn again).
    #[test]
    fn a_picture_of_an_animation_is_filtered_once_4_9() {
        // Ten pictures, a new one every fourth frame (15 a second, drawn at 60).
        let frames: Vec<Frame> = (1..=40).map(|f| Frame { set: f % 4 == 0, passes: 1, zoom: 1 }).collect();
        let played = play(&frames);
        eprintln!("ten pictures in 40 frames: {played:?}");
        assert_eq!((played.filtered, played.changes, played.again, played.needless), (10, 10, 10, 0), "filtered, shown, drawn again, drawn again for nothing");
    }

    /// Audit 4.9 (R4): with a frame drawn in two passes, the zoom changed with the picture, and
    /// a picture put in at every frame (each frame shows the one before), each frame still shows
    /// what the card holds, filtered only when it changes.
    #[test]
    fn a_picture_of_an_animation_in_two_passes_zoomed_or_fast_4_9() {
        let frame = |set, passes, zoom| Frame { set, passes, zoom };
        let frames = [
            frame(false, 1, 1),
            frame(false, 1, 1),
            frame(true, 1, 1),
            frame(false, 1, 1),
            frame(true, 2, 1),
            frame(false, 2, 1),
            frame(true, 1, 2),
            frame(false, 1, 2),
            frame(true, 1, 2),
            frame(true, 1, 2),
            frame(true, 1, 2),
            frame(false, 1, 2),
            frame(false, 1, 2),
        ];
        let played = play(&frames);
        eprintln!("in two passes, zoomed, fast: {played:?}");
        assert_eq!((played.filtered, played.needless), (played.changes, 0), "filtered as many times as what is shown changes, never drawn again for nothing");
    }

    /// Pages of different sizes (a TIFF: wide, tall, wide, then one of the same size), each fitted
    /// again (another zoom). A page put in the place of one of another size is a new texture on
    /// the card only at the end of its frame: that frame filtered the page before into the place
    /// laid out for the new one, stretched (a tall orchid shown wide for a moment, 4/12). With the
    /// filter off it was not seen: egui draws the new texture.
    #[test]
    fn a_page_of_another_size_is_never_shown_stretched() {
        let sizes = |v: u64| [[64, 32], [24, 48], [56, 20], [56, 20]][v.min(3) as usize];
        let frame = |set, passes, zoom| Frame { set, passes, zoom };
        let frames = [
            frame(false, 1, 1),
            frame(false, 1, 1),
            frame(true, 1, 2),
            frame(false, 1, 2),
            frame(false, 1, 2),
            frame(true, 2, 3),
            frame(false, 2, 3),
            frame(true, 1, 3),
            frame(false, 1, 3),
        ];
        let played = play_sized(&frames, sizes);
        eprintln!("pages of different sizes: {played:?}");
        // Once a page, from the frame after it was put in.
        assert_eq!((played.filtered, played.needless), (4, 0), "filtered, drawn again for nothing");
    }

    /// The rows read are rows of the picture: one as high as a texture can be, shown whole, has
    /// that many and not more; a part in the middle has its own and the filter's reach.
    #[test]
    fn the_rows_read_are_inside_the_picture() {
        assert_eq!(rows_read(0.0, 8192.0, 12.6, 8192), (0, 8192));
        assert_eq!(rows_read(100.0, 50.0, 4.5, 8192), (95, 60));
        assert_eq!(rows_read(8100.0, 92.0, 30.0, 8192), (8070, 122));
    }

    /// Audit 4.14 (a): what the two passes of `plan` make, on the processor, is what the filter
    /// makes of the whole picture: the rows pass reads only the rows `rows_read` gives, and the
    /// columns pass, reading those from `first`, comes to the same at the picture's edges and
    /// in its middle, with the steps just above 1 (the tightest reach) and large, with both
    /// filters, and for a picture as high as a texture can be (8192 rows), shown whole and its
    /// last tenth. The passes are made by `filtered`, the shader's sum written again: the WGSL
    /// itself is not run here.
    #[test]
    fn the_passes_planned_make_what_the_whole_picture_makes() {
        // A grey picture of noise, row by row.
        let noise = |[w, h]: [usize; 2]| {
            let mut seed = 0x2545_f491_u32;
            (0..w * h)
                .map(|_| {
                    seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    (seed >> 24) as f32
                })
                .collect::<Vec<f32>>()
        };
        // The part `uv` of `grey` made `out` pixels by the two passes of `plan`, as the card
        // would, and from the whole picture, each row and each column read where it is.
        let both = |grey: &[f32], size: [usize; 2], uv: egui::Rect, out: [usize; 2], mitchell: bool| {
            let [w, h] = size;
            let p = plan([w as u32, h as u32], uv, [out[0] as u32, out[1] as u32], mitchell);
            let [r, c] = p.passes;
            assert!(r.offset >= 0 && r.offset as usize + p.rows as usize <= h, "rows {} from {} of {h}", p.rows, r.offset);
            let rows = p.rows as usize;
            let mut mid = vec![0.0; out[0] * rows];
            for y in 0..rows {
                let row = (y as i32 + r.offset).clamp(0, r.last[1]) as usize;
                for x in 0..out[0] {
                    mid[y * out[0] + x] = filtered(|j| grey[row * w + j as usize], r.last[0] as i64, r.origin, r.step, x, mitchell);
                }
            }
            let mut whole = vec![0.0; out[0] * h];
            for y in 0..h {
                for x in 0..out[0] {
                    whole[y * out[0] + x] = filtered(|j| grey[y * w + j as usize], w as i64 - 1, r.origin, r.step, x, mitchell);
                }
            }
            let (x0, y0) = (uv.min.x * w as f32, uv.min.y * h as f32);
            assert_eq!((r.origin, r.step, c.step), (x0, uv.width() * w as f32 / out[0] as f32, uv.height() * h as f32 / out[1] as f32));
            let mut worst: f32 = 0.0;
            for y in 0..out[1] {
                for x in 0..out[0] {
                    let planned = filtered(|j| mid[j as usize * out[0] + x], c.last[1] as i64, c.origin, c.step, y, mitchell);
                    let truth = filtered(|j| whole[j as usize * out[0] + x], h as i64 - 1, y0, c.step, y, mitchell);
                    worst = worst.max((planned - truth).abs());
                }
            }
            (p, worst)
        };
        let part = |x: [f32; 2], y: [f32; 2]| egui::Rect::from_min_max(egui::pos2(x[0], y[0]), egui::pos2(x[1], y[1]));
        let all = part([0.0, 1.0], [0.0, 1.0]);
        let size = [40, 60];
        let grey = noise(size);
        for mitchell in [false, true] {
            // The whole picture: from its first row, all of them, as `resample_with` reads it.
            let (p, worst) = both(&grey, size, all, [16, 24], mitchell);
            assert_eq!((p.passes[0].offset, p.rows, p.passes[0].origin, p.passes[1].origin), (0, 60, 0.0, 0.0));
            assert!(worst < 1e-2, "whole, mitchell {mitchell}: {worst} away");
            for (what, uv, out) in [
                ("top, step just above 1", part([0.2, 0.8], [0.0, 0.3]), [20, 17]),
                ("middle, step just above 1", part([0.2, 0.8], [0.4, 0.6]), [20, 11]),
                ("bottom, step just above 1", part([0.0, 1.0], [0.7, 1.0]), [38, 17]),
                ("middle, step 4", part([0.1, 0.9], [0.3, 0.7]), [8, 6]),
                ("whole, step 10", all, [4, 6]),
            ] {
                let (p, worst) = both(&grey, size, uv, out, mitchell);
                assert!(worst < 1e-2, "{what}, mitchell {mitchell}: {worst} away, {p:?}");
            }
        }
        // As high as a texture can be: shown whole, all its rows and not more; its last tenth,
        // where the rows are counted near 8192. There the centres of the whole picture's
        // filter, near 7400, are f32 to about 5e-4 of a pixel, those of the passes from the
        // first row read: up to 0.04 of 255 apart (4/12/2026; elsewhere up to 0.0005). The
        // limits leave five times as much or more, for another system's sine; passes that read
        // from one row off, or with a reach cut short (2.3 apart), fail (tried by changing
        // `plan`).
        let size = [4, 8192];
        let grey = noise(size);
        for mitchell in [false, true] {
            let (p, worst) = both(&grey, size, all, [1, 1000], mitchell);
            assert_eq!((p.passes[0].offset, p.rows), (0, 8192));
            assert!(worst < 1e-2, "8192 whole, mitchell {mitchell}: {worst} away");
            let (p, worst) = both(&grey, size, part([0.0, 1.0], [0.9, 1.0]), [3, 700], mitchell);
            assert!(p.passes[0].offset > 7000 && worst < 0.2, "8192, last tenth, mitchell {mitchell}: {worst} away, {p:?}");
        }
    }

    /// Audit 4.10: a slot made for a large picture (a photo of 8192 × 5462 fitted to a window of
    /// 1920 × 1080: the rows pass 1792 × 5632, 8 bytes a pixel, 80 MB) is made again smaller when a
    /// picture asks for less than half of it on a side; zooming a little keeps it. It only grew:
    /// the largest of the session stayed.
    #[test]
    fn the_slot_comes_down_4_10() {
        let max = 16384;
        let big = [1792, 5632];
        let bytes = |s: Option<[u32; 2]>| s.map(|[w, h]| w as u64 * h as u64 * 8);
        // A landscape photo fitted after it.
        let after = slot_size(Some(big), [1700, 1080], max, true);
        eprintln!("rows pass after a smaller picture: {after:?}, {:?} bytes (before {:?})", bytes(after), bytes(Some(big)));
        assert_eq!(after, Some([1792, 1280]));
        // Zooming a little: kept.
        assert_eq!(slot_size(Some(big), [1600, 4000], max, true), None);
        // Larger: grown, as before; and the first one.
        assert_eq!(slot_size(Some([1024, 1024]), [1100, 900], max, true), Some([1280, 1024]));
        assert_eq!(slot_size(Some([1024, 1024]), [1100, 900], max, false), Some([1280, 1024]));
        assert_eq!(slot_size(None, [10, 10], max, false), Some([256, 256]));
        // Smaller only once asked for less during `SETTLE` frames in a row (a zoom dragged down
        // and up again, a portrait among landscapes): until then kept.
        assert_eq!(slot_size(Some(big), [1700, 1080], max, false), None);
        let mut small = 0;
        // Once asked for as much at the third frame: from the fourth, 35 frames in a row.
        let frames = (0..SETTLE + 8).map(|f| f != 2).map(|could| {
            small = small_frames(small, could);
            small >= SETTLE
        });
        assert_eq!(frames.filter(|s| *s).count(), 6, "made smaller only after {SETTLE} frames in a row");
    }

    /// Audit 4.10, second proposal: columns first, for a smaller picture between the passes. The
    /// viewer, the slideshow, the pane of "Save in another format" and the editor show a picture
    /// at one scale on both sides (`paint`, `edit_page::canvas`), so the rows pass writes
    /// `out[0]` × the rows read and a columns pass first would write the columns read × `out[1]`:
    /// the same pixels, but for the filter's reach beyond a part and the rounding of `out`. What
    /// is kept on the card differs only by the rounding to `GRAIN`: less for tall narrow pictures
    /// (a long screenshot), more for most photos. Choosing the order picture by picture would
    /// also grow the slot on both sides: a portrait, then a landscape photo, 138 MB where the rows
    /// pass first keeps 81 MB. So the order stays.
    #[test]
    fn the_order_of_the_passes_4_10() {
        // As the graphics card of the viewer allows (`render_gpu`).
        let max = 8192;
        // A picture of `size` at `scale`, the part of it a window of `window` pixels shows (the
        // whole picture when fitted), as `resampled` gets it: the size shown, then the first pass
        // rows first and columns first.
        let passes = |size: [u32; 2], window: [f32; 2], scale: Option<f32>| {
            let [w, h] = size.map(|v| v as f32);
            let s = scale.unwrap_or((window[0] / w).min(window[1] / h));
            let part = [w.min(window[0] / s), h.min(window[1] / s)];
            let start = [(w - part[0]) / 2.0, (h - part[1]) / 2.0];
            let out = [(part[0] * s).round() as u32, (part[1] * s).round() as u32];
            let read = |k: usize| rows_read(start[k], part[k], LOBES * width(part[k] / out[k] as f32), size[k]).1;
            (out, [out[0], read(1)], [read(0), out[1]])
        };
        let px = |s: [u32; 2]| s[0] as u64 * s[1] as u64;
        let kept = |s: [u32; 2]| slot_size(None, s, max, false).map_or(0, |s| px(s) * 8);
        let mb = |b: u64| b as f64 / 1e6;
        for window in [[1920.0, 1080.0], [3840.0, 2160.0]] {
            for (size, scale) in [([8192, 5462], None), ([5462, 8192], None), ([6000, 4000], None), ([4032, 3024], None), ([3024, 4032], None), ([1080, 8000], None), ([8192, 5462], Some(0.5)), ([8192, 5462], Some(0.8))] {
                let (out, rows, columns) = passes(size, window, scale);
                eprintln!("{size:?} at {scale:?} in {window:?}, shown {out:?}: rows first {rows:?} {:.0} MB, columns first {columns:?} {:.0} MB", mb(kept(rows)), mb(kept(columns)));
                // The same work: within the rounding of `out` (half a pixel of the picture on
                // each side, times the other side) and the filter's reach beyond a part.
                let (a, b) = (px(rows) as f64, px(columns) as f64);
                assert!((a - b).abs() / a < 0.01, "{size:?} {window:?}: {a} and {b} pixels");
            }
        }
        // A photo fitted to 1920 × 1080: rows first keeps 81 MB, columns first 84 MB.
        let (_, rows, columns) = passes([8192, 5462], [1920.0, 1080.0], None);
        assert_eq!((rows, kept(rows), kept(columns)), ([1620, 5462], 80_740_352, 83_886_080));
        // A long screenshot: columns first keeps less, 13 MB instead of 17.
        let (_, rows, columns) = passes([1080, 8000], [1920.0, 1080.0], None);
        assert_eq!((kept(rows), kept(columns)), (16_777_216, 13_107_200));
        // Picture by picture the smaller: a portrait columns first, then a landscape photo rows
        // first. The slot grows on both sides and never comes down (1620 is more than half of
        // 3072); rows first for both, as today, it keeps 81 MB.
        let (_, portrait_rows, portrait_columns) = passes([3024, 4032], [1920.0, 1080.0], None);
        assert!(kept(portrait_columns) < kept(portrait_rows));
        let (_, landscape, _) = passes([8192, 5462], [1920.0, 1080.0], None);
        let mixed = slot_size(slot_size(None, portrait_columns, max, false), landscape, max, true).unwrap();
        let today = slot_size(slot_size(None, portrait_rows, max, false), landscape, max, true).unwrap();
        eprintln!("mixed {mixed:?} {:.0} MB, rows first {today:?} {:.0} MB", mb(px(mixed) * 8), mb(px(today) * 8));
        assert_eq!((mixed, px(mixed) * 8, px(today) * 8), ([3072, 5632], 138_412_032, 80_740_352));
    }

    /// A flat grey stays the same grey (the weights add up to one).
    #[test]
    fn flat_grey_stays() {
        let v = resample(&[100.0; 40 * 30], [40, 30], [25, 19]);
        assert!(v.iter().all(|g| (g - 100.0).abs() < 1e-3));
    }
}
