//! What some objects of the editor take from the photo itself, without the interface: the part
//! a lens magnifies, the highlighter's multiply. The same functions make the preview (smaller)
//! and the saved file (full size).

use std::hash::{Hash, Hasher};

use image::{DynamicImage, RgbaImage, imageops};

use resvg::usvg;

use super::doc::{Area, Doc, Obj, Pixels, Preview, Pt, Shape};

/// A filter's pixels, for a lens over it: its box, the box they lie on (`layer_box`) and them
/// (at any size).
pub type Filtered<'a> = (Area, Area, &'a RgbaImage);

/// A highlighter on the pixels under it: its box and what it multiplies each colour by
/// (`highlight_factor`).
pub type Mark = (Area, [f32; 3]);

/// The previews of the filters and the highlighters made again where missing, made for another
/// box, amount or colour, less sharp than `side` (the longest side it is to have) asks, or made
/// over something else. In the order the saved file applies them (`edit::save::paint`): the
/// filters in theirs, each over the filters before it, then the highlighters, each over all the
/// filters and the highlighters before it; so where they overlap the screen shows what the file
/// has (issue #58). Returns how many were made.
pub fn refresh_layers(doc: &mut Doc, photo: &DynamicImage, side: impl Fn(&Shape) -> f32) -> usize {
    let filters = (0..doc.objects.len()).filter(|&i| matches!(doc.objects[i].shape, Shape::Filter { .. }));
    let marks = (0..doc.objects.len()).filter(|&i| matches!(doc.objects[i].shape, Shape::Highlight { .. }));
    let order: Vec<usize> = filters.chain(marks).collect();
    let mut made = 0;
    for i in order {
        let o = &doc.objects[i];
        let (Shape::Filter { area, preview, .. } | Shape::Highlight { area, preview }) = &o.shape else { continue };
        let along = matches!(o.shape, Shape::Filter { filter: super::filter::Filter::Pixelate, .. });
        let area = layer_box(doc, area, along, photo);
        let scale = (side(&o.shape) / area.w.max(area.h)).min(1.0);
        let (filtered, marks, under) = beneath(doc, i);
        let key = own_key(o, under);
        // Made for this box and key, and as sharp as it is to be now.
        let sharp = |p: &Pixels| p.image().width() + 1 >= (area.w * scale).round() as u32;
        if preview.0.as_ref().is_some_and(|(a, k, p)| *a == area && *k == key && sharp(p)) {
            continue;
        }
        let mut part = doc.pixels_under_at(photo, &area, scale);
        on_photo(&mut part, &area, &filtered, &marks);
        let pixels = match &o.shape {
            Shape::Filter { filter, amount, .. } => super::filter::apply(&DynamicImage::ImageRgba8(part), *filter, *amount, scale).to_rgba8(),
            _ => {
                highlighted(&mut part, o.style.color);
                part
            }
        };
        if let Some(p) = doc.objects[i].shape.preview_mut() {
            *p = Preview(Some((area, key, Pixels::new(pixels))));
        }
        made += 1;
    }
    made
}

/// The box the pixels of the preview of a filter or highlighter over `area` lie on: for a box
/// turned on the document the upright box around it on the photo's whole pixels, not past the
/// photo, filtered as the saved file filters it (`save::filter_in_place`) and cut to `area` where
/// drawn; taken along the box and drawn turned back, the photo was resampled twice, softer than
/// the file (2026-12-10). With a free angle the image is resampled once more, as the photo around
/// it. `area` itself when upright, or `along` (Pixelate, whose blocks go along the box's sides, as
/// the file has them). Never on the image's angle: turning the image does not make it again.
pub fn layer_box(doc: &Doc, area: &Area, along: bool, photo: &DynamicImage) -> Area {
    if along || (area.rot / 90.0 - (area.rot / 90.0).round()).abs() * 90.0 < 1e-3 {
        return *area;
    }
    let (s, c) = area.rot.to_radians().sin_cos();
    // A pixel more on every side: whole pixels round its sides.
    let (ex, ey) = ((c.abs() * area.w + s.abs() * area.h) / 2.0 + 1.0, (s.abs() * area.w + c.abs() * area.h) / 2.0 + 1.0);
    let (w, h) = (photo.width() as f32, photo.height() as f32);
    let (fw, fh) = if doc.turn.parts().1 % 2 == 1 { (h, w) } else { (w, h) };
    let (l, t) = ((area.centre.x - ex).max(-fw / 2.0), (area.centre.y - ey).max(-fh / 2.0));
    let (r, b) = ((area.centre.x + ex).min(fw / 2.0), (area.centre.y + ey).min(fh / 2.0));
    if r <= l || b <= t {
        return *area;
    }
    doc.on_pixels(Area { centre: Pt::new((l + r) / 2.0, (t + b) / 2.0), w: r - l, h: b - t, rot: 0.0 }, (photo.width(), photo.height()))
}

/// The filters of `doc` with their previews, for a lens.
pub fn filtered(doc: &Doc) -> Vec<Filtered<'_>> {
    doc.objects.iter().filter_map(|f| if let Shape::Filter { area, preview: Preview(Some((at, _, p))), .. } = &f.shape { Some((*area, *at, p.image())) } else { None }).collect()
}

/// The filters of `doc` over the box `part`, pixel by pixel as the saved file has them, each as `Filtered`
/// has it: made only where the part, or a filter after it, takes its pixels, not the whole box of
/// each, that on a large photo took seconds at every copy (R32.3). Pixelate alone is made whole, its
/// blocks going from the corner of its box.
pub fn filtered_under(doc: &Doc, photo: &DynamicImage, part: &Area) -> Vec<(Area, Area, RgbaImage)> {
    use super::filter::Filter;
    let (w, h) = (photo.width() as f32 / 2.0, photo.height() as f32 / 2.0);
    let half = if doc.turn.parts().1 % 2 == 1 { Pt::new(h, w) } else { Pt::new(w, h) };
    // From the last one back, where each is taken.
    let (mut taken, mut order) = (vec![*part], Vec::new());
    for o in doc.objects.iter().rev() {
        let Shape::Filter { area, filter, amount, .. } = &o.shape else { continue };
        let along = *filter == Filter::Pixelate;
        let whole = layer_box(doc, area, along, photo);
        // How far around a pixel the filter looks, and more.
        let around = if matches!(filter, Filter::Blur | Filter::Sharpen) { 4.0 * amount + 2.0 } else { 0.0 };
        let Some(at) = taken_of([&whole, area], &taken, around, half) else { continue };
        let at = if along { whole } else { at };
        taken.push(at);
        order.push((*area, at, *filter, *amount));
    }
    let mut made: Vec<(Area, Area, RgbaImage)> = Vec::new();
    for (area, at, filter, amount) in order.into_iter().rev() {
        let before: Vec<Filtered> = made.iter().map(|(a, at, p)| (*a, *at, p)).collect();
        let under = under(doc, photo, &at, 1.0, &before);
        made.push((area, at, super::filter::apply(&DynamicImage::ImageRgba8(under), filter, amount, 1.0).to_rgba8()));
    }
    made
}

/// The box, on whole pixels of the photo (`half` its sides from its centre), of what the boxes `taken`
/// take of a filter, with `around` pixels more on every side, not past what the file filters: `whole`, its
/// `layer_box`, and the upright box around its own `area`. `None`: nothing.
fn taken_of([whole, area]: [&Area; 2], taken: &[Area], around: f32, half: Pt) -> Option<Area> {
    let bounds = |a: &Area| {
        let (s, c) = a.rot.to_radians().sin_cos();
        let (ex, ey) = ((c.abs() * a.w + s.abs() * a.h) / 2.0, (s.abs() * a.w + c.abs() * a.h) / 2.0);
        [a.centre.x - ex, a.centre.y - ey, a.centre.x + ex, a.centre.y + ey]
    };
    let (w, a) = (bounds(whole), bounds(area));
    let w = [w[0].max(a[0]), w[1].max(a[1]), w[2].min(a[2]), w[3].min(a[3])];
    let touching = taken.iter().map(bounds).filter(|a| a[0] < w[2] && a[2] > w[0] && a[1] < w[3] && a[3] > w[1]);
    let all = touching.reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])])?;
    // A side a hair over a pixel's edge is on it.
    let low = |v: f32, end: f32, half: f32| ((v - around).max(end) + half + 0.01).floor() - half;
    let high = |v: f32, end: f32, half: f32| ((v + around).min(end) + half - 0.01).ceil() - half;
    let (l, t) = (low(all[0], w[0], half.x), low(all[1], w[1], half.y));
    let (r, b) = (high(all[2], w[2], half.x).max(l + 1.0), high(all[3], w[3], half.y).max(t + 1.0));
    Some(Area { centre: Pt::new((l + r) / 2.0, (t + b) / 2.0), w: r - l, h: b - t, rot: 0.0 })
}

/// What the saved file has already put on the photo where the filter or highlighter `i` goes:
/// for a filter the filters before it, for a highlighter all the filters and the highlighters
/// before it; only those whose box reaches `i`'s. The filters as their previews (each made over
/// those before it). With a key that changes when any of it does.
fn beneath(doc: &Doc, i: usize) -> (Vec<Filtered<'_>>, Vec<Mark>, u64) {
    let mut h = std::hash::DefaultHasher::new();
    let (mut filtered, mut marks) = (Vec::new(), Vec::new());
    let Some(me) = doc.objects[i].shape.area() else { return (filtered, marks, 0) };
    let mark = matches!(doc.objects[i].shape, Shape::Highlight { .. });
    for (j, o) in doc.objects.iter().enumerate() {
        let before = j < i;
        match &o.shape {
            Shape::Filter { area, preview, .. } if (before || mark) && reaches(area, me) => {
                hash_area(&mut h, area);
                if let Some((at, key, p)) = &preview.0 {
                    (key, p.image().dimensions()).hash(&mut h);
                    filtered.push((*area, *at, p.image()));
                }
            }
            Shape::Highlight { area, .. } if before && mark && reaches(area, me) => {
                let f = highlight_factor(o.style.color, o.style.opacity);
                hash_area(&mut h, area);
                f.map(f32::to_bits).hash(&mut h);
                marks.push((*area, f));
            }
            _ => {}
        }
    }
    (filtered, marks, h.finish())
}

/// The key of a filter's or highlighter's preview: its own amount or colour, and `under`.
fn own_key(o: &Obj, under: u64) -> u64 {
    let mut h = std::hash::DefaultHasher::new();
    match &o.shape {
        Shape::Filter { filter, amount, .. } => (*filter, amount.to_bits()).hash(&mut h),
        _ => o.style.color.hash(&mut h),
    }
    under.hash(&mut h);
    h.finish()
}

fn hash_area(h: &mut impl Hasher, a: &Area) {
    [a.centre.x, a.centre.y, a.w, a.h, a.rot].map(f32::to_bits).hash(h);
}

/// Whether the boxes `a` and `b` may overlap (their circles do).
fn reaches(a: &Area, b: &Area) -> bool {
    let d = (a.centre.x - b.centre.x).hypot(a.centre.y - b.centre.y);
    d <= (a.w.hypot(a.h) + b.w.hypot(b.h)) / 2.0
}

/// The highlighters of `doc`, as they multiply the pixels under them.
fn all_marks(doc: &Doc) -> Vec<Mark> {
    doc.objects.iter().filter_map(|o| if let Shape::Highlight { area, .. } = o.shape { Some((area, highlight_factor(o.style.color, o.style.opacity))) } else { None }).collect()
}

/// The photo under `area` at `scale` with the filters `filtered` on it, in their order (each over
/// those before it): what a filter of the saved file is applied to.
pub fn under(doc: &Doc, photo: &DynamicImage, area: &Area, scale: f32, filtered: &[Filtered]) -> RgbaImage {
    let mut part = doc.pixels_under_at(photo, area, scale);
    on_photo(&mut part, area, filtered, &[]);
    part
}

/// What a lens over `area` shows: the photo under a box `zoom` times smaller around the same
/// centre, stretched smoothly to the size of the lens, at most `max` pixels a side; with the
/// filters (`filtered`) and the cover boxes of `doc` on it, whatever their order, so it never
/// shows what they hide. With `objects` (those drawn before the lens, and the fonts) the
/// highlighters and those objects too, drawn in the lens's own axes at its own size: sharp at
/// any angle of the lens or of the image.
pub fn lens(doc: &Doc, photo: &DynamicImage, area: &Area, (zoom, max): (f32, u32), filtered: &[Filtered], objects: Option<(&[Obj], &usvg::Options)>) -> RgbaImage {
    #[cfg(test)]
    LENSES.with(|n| n.set(n.get() + 1));
    let small = Area { w: area.w / zoom, h: area.h / zoom, ..*area };
    let k = (max as f32 / area.w.max(area.h)).min(1.0);
    let (w, h) = (((area.w * k).round() as u32).max(1), ((area.h * k).round() as u32).max(1));
    // Read at the size it is shown, never more than a pixel for a pixel of the photo.
    let mut part = doc.pixels_under_at(photo, &small, (k * zoom).min(1.0));
    let marks = if objects.is_some() { all_marks(doc) } else { Vec::new() };
    on_photo(&mut part, &small, filtered, &marks);
    let mut part = imageops::resize(&part, w, h, imageops::FilterType::Triangle);
    if let Some((before, options)) = objects
        && let Some(drawn) = super::render::local(before, &small, (w, h), options)
    {
        over(&mut part, &drawn);
    }
    covered(doc, &mut part, &small);
    part
}

/// The pixels of the box `a` along its own sides, one a pixel of `part`, from the document.
fn points(part: &RgbaImage, a: &Area) -> impl Fn(u32, u32) -> Pt + use<> {
    let (w, h, a) = (part.width() as f32, part.height() as f32, *a);
    let (s, c) = a.rot.to_radians().sin_cos();
    move |u, v| {
        let (x, y) = ((u as f32 + 0.5) * a.w / w - a.w / 2.0, (v as f32 + 0.5) * a.h / h - a.h / 2.0);
        Pt::new(a.centre.x + x * c - y * s, a.centre.y + x * s + y * c)
    }
}

/// The filters on `part`, the box `a` of the document (a pixel of a filter's box takes the
/// filter's pixel there, the last one's where they overlap), then the highlighters `marks`
/// multiplied in.
fn on_photo(part: &mut RgbaImage, a: &Area, filtered: &[Filtered], marks: &[Mark]) {
    if marks.is_empty() && filtered.is_empty() {
        return;
    }
    let at = points(part, a);
    for (u, v, px) in part.enumerate_pixels_mut() {
        let p = at(u, v);
        for (box_, at, pixels) in filtered {
            if local(box_, p, 0.0).is_some()
                && let Some((fx, fy)) = local(at, p, f32::INFINITY)
            {
                let (fw, fh) = pixels.dimensions();
                *px = *pixels.get_pixel(((fx * fw as f32 / at.w) as u32).min(fw - 1), ((fy * fh as f32 / at.h) as u32).min(fh - 1));
            }
        }
        for (box_, f) in marks {
            if local(box_, p, 0.0).is_some() {
                for k in 0..3 {
                    px[k] = (px[k] as f32 * f[k]).round() as u8;
                }
            }
        }
    }
}

/// The cover boxes on `part`: a pixel one touches (within a pixel of `part`) takes its colour.
fn covered(doc: &Doc, part: &mut RgbaImage, a: &Area) {
    let covers: Vec<(Area, [u8; 3])> = doc.objects.iter().filter_map(|o| if let Shape::Cover(c) = o.shape { Some((c, o.style.color)) } else { None }).collect();
    if covers.is_empty() {
        return;
    }
    let reach = (a.w / part.width() as f32).max(a.h / part.height() as f32);
    let at = points(part, a);
    for (u, v, px) in part.enumerate_pixels_mut() {
        let p = at(u, v);
        for (box_, [r, g, b]) in &covers {
            if local(box_, p, reach).is_some() {
                *px = image::Rgba([*r, *g, *b, 255]);
            }
        }
    }
}

/// The pixmap `p` (premultiplied, as large) laid over `part`.
fn over(part: &mut RgbaImage, p: &resvg::tiny_skia::Pixmap) {
    for (px, s) in part.pixels_mut().zip(p.pixels()) {
        let a = s.alpha() as f32 / 255.0;
        if a == 0.0 {
            continue;
        }
        for (k, v) in [s.red(), s.green(), s.blue()].into_iter().enumerate() {
            px[k] = (v as f32 + px[k] as f32 * (1.0 - a)).round().min(255.0) as u8;
        }
        px[3] = (255.0 * a + px[3] as f32 * (1.0 - a)).round() as u8;
    }
}

/// Where `p` is in the box `a`, from its top left corner along its sides; `None` outside it by
/// more than `tol`.
fn local(a: &Area, p: Pt, tol: f32) -> Option<(f32, f32)> {
    let d = super::geom::turned(Pt::new(p.x - a.centre.x, p.y - a.centre.y), -a.rot);
    (d.x.abs() <= a.w / 2.0 + tol && d.y.abs() <= a.h / 2.0 + tol).then(|| ((d.x + a.w / 2.0).clamp(0.0, a.w), (d.y + a.h / 2.0).clamp(0.0, a.h)))
}

#[cfg(test)]
thread_local! {
    /// Parts of the photo made on this thread (`lens`): a lens, or Copy of the part chosen, which
    /// the editor's frame only asks for (audit 5.14).
    pub static LENSES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// What a lens's picture depends on besides its box and zoom: the cover boxes and the filters
/// (with the key of their preview), and all the objects for a lens that shows them. When it
/// changes, the previews of the lenses are made again.
pub fn hiders_key(doc: &Doc) -> u64 {
    let mut h = std::hash::DefaultHasher::new();
    // A lens with the objects: any of them (but the lenses, whose previews these are).
    if doc.objects.iter().any(|o| matches!(o.shape, Shape::Lens { .. }) && o.style.with_objects) {
        for o in doc.objects.iter().filter(|o| !matches!(o.shape, Shape::Lens { .. })) {
            format!("{o:?}").hash(&mut h);
        }
    }
    for o in &doc.objects {
        let (area, more) = match &o.shape {
            Shape::Cover(a) => (a, [o.style.color[0] as f32, o.style.color[1] as f32, o.style.color[2] as f32, 0.0]),
            Shape::Filter { area, filter, amount, preview } => {
                preview.0.as_ref().map(|(_, k, _)| *k).hash(&mut h);
                (area, [*filter as u8 as f32, *amount, 0.0, 1.0])
            }
            _ => continue,
        };
        for v in [area.centre.x, area.centre.y, area.w, area.h, area.rot].into_iter().chain(more) {
            v.to_bits().hash(&mut h);
        }
    }
    h.finish()
}

/// What the highlighter does to each colour of a pixel: times this. The photo multiplied by
/// `colour`, at `opacity` (1: in full; white becomes the colour, black stays black).
pub fn highlight_factor(colour: [u8; 3], opacity: f32) -> [f32; 3] {
    colour.map(|c| 1.0 - opacity * (1.0 - c as f32 / 255.0))
}

/// The highlighter's preview: `colour` multiplied in full into the pixels, the alpha as it was;
/// its opacity is the drawing's (`highlight_factor` at that opacity).
pub fn highlighted(pixels: &mut RgbaImage, colour: [u8; 3]) {
    let f = highlight_factor(colour, 1.0);
    for p in pixels.pixels_mut() {
        for k in 0..3 {
            p[k] = (p[k] as f32 * f[k]).round() as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use image::{Rgb, RgbImage};

    use super::*;
    use crate::edit::doc::Pt;

    /// The highlighter: yellow keeps black black, makes white yellow and grey a darker yellow;
    /// at half opacity half way.
    #[test]
    fn multiply() {
        let mut px = RgbaImage::from_fn(3, 1, |x, _| {
            let v = [0, 255, 128][x as usize];
            image::Rgba([v, v, v, 200])
        });
        highlighted(&mut px, [255, 230, 0]);
        assert_eq!((px.get_pixel(0, 0).0, px.get_pixel(1, 0).0, px.get_pixel(2, 0).0), ([0, 0, 0, 200], [255, 230, 0, 200], [128, 115, 0, 200]));
        assert_eq!(highlight_factor([255, 0, 128], 0.5), [1.0, 0.5, 0.5 + 0.5 * 128.0 / 255.0]);
    }

    /// A part chosen between pixels is copied as the photo's pixels, byte for byte: the box goes
    /// on whole pixels first (it came out resampled, a little soft), also after a quarter turn.
    #[test]
    fn part_copied_exactly() {
        use crate::transform::Op;
        let src = RgbaImage::from_fn(37, 23, |x, y| image::Rgba([(x * 7) as u8, (y * 11) as u8, ((x * y) % 251) as u8, 255]));
        let photo = DynamicImage::ImageRgba8(src.clone());
        let mut doc = Doc::new(37, 23, None);
        // Left 5.3, top 4.6 from the corner, 10.4 × 7.7: pixels 5..15 and 5..13.
        let drag = Area { centre: Pt::new(5.3 + 5.2 - 18.5, 4.6 + 3.85 - 11.5), w: 10.4, h: 7.7, rot: 0.0 };
        let a = doc.on_pixels(drag, (37, 23));
        let part = lens(&doc, &photo, &a, (1.0, 8000), &[], Some((&[], &crate::decode::usvg_options())));
        assert_eq!(part, imageops::crop_imm(&src, 5, 5, 10, 8).to_image());
        // A quarter turn: the box is on the turned image, 23 wide.
        doc.turned(Op::Cw);
        let turned = DynamicImage::ImageRgba8(imageops::rotate90(&src));
        let drag = Area { centre: Pt::new(2.6 + 3.1 - 11.5, 7.4 + 4.15 - 18.5), w: 6.2, h: 8.3, rot: 0.0 };
        let a = doc.on_pixels(drag, (37, 23));
        let part = lens(&doc, &photo, &a, (1.0, 8000), &[], None);
        assert_eq!(part, imageops::crop_imm(turned.as_rgba8().unwrap(), 3, 7, 6, 8).to_image());
        // A tilted box stays as it is.
        let tilted = Area { rot: 3.0, ..drag };
        assert_eq!(doc.on_pixels(tilted, (37, 23)), tilted);
    }

    /// A filter or highlighter's preview is made again when what is under it changes (a filter
    /// before it moved), and only then: one away from the others stays as it was.
    #[test]
    fn layers_made_again_when_under_changes() {
        use crate::edit::doc::{Obj, Style};
        let photo = DynamicImage::ImageRgb8(RgbImage::from_pixel(60, 40, Rgb([200; 3])));
        let mut doc = Doc::new(60, 40, None);
        let area = |x| Area { centre: Pt::new(x, 0.0), w: 10.0, h: 10.0, rot: 0.0 };
        let filter = |x| Obj { shape: Shape::Filter { area: area(x), filter: crate::edit::filter::Filter::Gray, amount: 0.0, preview: Default::default() }, style: Style::default() };
        doc.objects = vec![filter(-4.0), Obj { shape: Shape::Highlight { area: area(0.0), preview: Default::default() }, style: Style::highlighter() }, filter(24.0)];
        assert_eq!(refresh_layers(&mut doc, &photo, |_| 100.0), 3);
        if let Some(a) = doc.objects[0].shape.area_mut() {
            a.centre.x = -2.0;
        }
        assert_eq!(refresh_layers(&mut doc, &photo, |_| 100.0), 2, "the filter moved and the highlighter over it");
        doc.objects[1].style.opacity = 0.5;
        assert_eq!(refresh_layers(&mut doc, &photo, |_| 100.0), 0, "its own opacity is the drawing's");
        if let Some(a) = doc.objects[2].shape.area_mut() {
            a.centre.x = 22.0;
        }
        assert_eq!(refresh_layers(&mut doc, &photo, |_| 100.0), 1, "away from the others");
    }

    /// Reading again after the audit 0.80.0, R32.3: of the filters over a part only what it takes is
    /// made, with what a blur after them looks at around it; one away from the part is not made.
    #[test]
    fn filters_made_only_under_the_part() {
        use crate::edit::{doc::Obj, filter::Filter};
        let photo = DynamicImage::ImageRgb8(RgbImage::from_pixel(900, 600, Rgb([200; 3])));
        let mut doc = Doc::new(900, 600, None);
        let filter = |x: f32, w: f32, filter, amount| Obj { shape: Shape::Filter { area: Area { centre: Pt::new(x, 0.0), w, h: 600.0, rot: 0.0 }, filter, amount, preview: Default::default() }, style: Default::default() };
        doc.objects = vec![filter(0.0, 900.0, Filter::Gray, 0.0), filter(400.0, 20.0, Filter::Sepia, 0.0), filter(0.0, 900.0, Filter::Blur, 3.0)];
        let part = Area { centre: Pt::new(10.0, 20.0), w: 40.0, h: 30.0, rot: 0.0 };
        let made = filtered_under(&doc, &photo, &part);
        assert_eq!(made.iter().map(|(_, _, p)| p.dimensions()).collect::<Vec<_>>(), [(68, 58), (68, 58)]);
    }

    /// A lens over a cover box shows the box, also where only its edge is in view; over a filter
    /// it shows the filter's pixels; elsewhere the photo.
    #[test]
    fn lens_shows_what_hides() {
        let photo = DynamicImage::ImageRgb8(RgbImage::from_pixel(60, 40, Rgb([255; 3])));
        let mut doc = Doc::new(60, 40, None);
        doc.objects.push(crate::edit::doc::Obj { shape: Shape::Cover(Area { centre: Pt::new(-2.0, 0.0), w: 4.0, h: 4.0, rot: 0.0 }), style: crate::edit::doc::Style { color: [0, 0, 255], ..Default::default() } });
        let area = Area { centre: Pt::new(0.0, 0.0), w: 20.0, h: 20.0, rot: 0.0 };
        let filtered = RgbaImage::from_pixel(2, 2, image::Rgba([0, 255, 0, 255]));
        let f = Area { centre: Pt::new(4.0, 0.0), w: 4.0, h: 4.0, rot: 0.0 };
        let l = lens(&doc, &photo, &area, (2.0, 8000), &[(f, f, &filtered)], None);
        // The lens's 10 × 10 of photo from -5 to 5, twice as large: the cover from -4 to 0 at 2..10,
        // the filter from 2 to 6 at 14..20.
        assert_eq!((l.get_pixel(5, 10).0, l.get_pixel(17, 10).0, l.get_pixel(10, 2).0), ([0, 0, 255, 255], [0, 255, 0, 255], [255; 4]));
    }

    /// A part copied as it is seen (a lens of 1× with its objects): a line drawn over it is in it.
    #[test]
    fn part_with_objects() {
        use crate::edit::doc::{Obj, Style};
        let photo = DynamicImage::ImageRgb8(RgbImage::from_pixel(60, 40, Rgb([255; 3])));
        let mut doc = Doc::new(60, 40, None);
        doc.objects.push(Obj { shape: Shape::Line(Pt::new(-20.0, 0.0), Pt::new(20.0, 0.0), None), style: Style { color: [0, 0, 255], width: 2.0, ..Style::default() } });
        let area = Area { centre: Pt::new(0.0, 0.0), w: 20.0, h: 10.0, rot: 0.0 };
        let part = lens(&doc, &photo, &area, (1.0, 8000), &[], Some((&doc.objects, &crate::edit::render::tests::options())));
        assert_eq!((part.dimensions(), part.get_pixel(10, 5).0, part.get_pixel(10, 1).0), ((20, 10), [0, 0, 255, 255], [255; 4]));
    }

    /// A lens 3 times: a white square of 4 pixels in the middle of the photo fills 12 in the
    /// lens; the preview is the same at a smaller size.
    #[test]
    fn lens_magnifies() {
        let photo = DynamicImage::ImageRgb8(RgbImage::from_fn(60, 40, |x, y| if (28..32).contains(&x) && (18..22).contains(&y) { Rgb([255; 3]) } else { Rgb([0; 3]) }));
        let doc = Doc::new(60, 40, None);
        let area = Area { centre: Pt::new(0.0, 0.0), w: 30.0, h: 30.0, rot: 0.0 };
        let full = lens(&doc, &photo, &area, (3.0, 8000), &[], None);
        assert_eq!(full.dimensions(), (30, 30));
        // Smoothed at the edges: white well inside the 9..21 of the square, black outside it.
        assert_eq!((full.get_pixel(15, 15).0, full.get_pixel(11, 11).0, full.get_pixel(3, 3).0, full.get_pixel(26, 15).0), ([255; 4], [255; 4], [0, 0, 0, 255], [0, 0, 0, 255]));
        let small = lens(&doc, &photo, &area, (3.0, 15), &[], None);
        assert_eq!((small.dimensions(), small.get_pixel(7, 7).0), ((15, 15), [255; 4]));
    }
}
