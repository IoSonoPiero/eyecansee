//! Resize (#114), without the interface: the size asked in the window (`Form`) and the document
//! made to it (`resized`). The photo is resampled from the original, with the filters and the
//! sizes of Convert and resize (`batch::Filter`, `batch::target`); what is drawn on it and the
//! crop are scaled by as much, so the editor goes on in pixels of the new size. The size is a part
//! of the document (`Doc::scale`): Undo and Redo take it back and forth like any other step, and
//! every save starts again from the original (`at_size`), never from a photo resized twice.

use std::borrow::Cow;

use crate::batch::{self, Filter, Size};
use crate::encode::Original;
use crate::rotate::Crop;

use super::doc::{Area, Doc, Obj, Preview, Pt, Shape};

/// No side longer, as a new image.
pub const MAX_SIDE: u32 = crate::new_image::MAX_SIDE;
/// As Convert and resize.
pub const MAX_PERCENT: u32 = 1000;

/// The largest a crop may be: its sides, and its pixels in all.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Most {
    pub w: f32,
    pub h: f32,
    pub pixels: f32,
}

/// The largest crop of an image of `iw` × `ih` as it stands: `MAX_SIDE` a side and as many pixels
/// as a new image may have, or the image's own when it is larger, so a photo is never cut by the
/// limit (audit 5.10). With the sides alone, two of them dragged far made 400 megapixels of a
/// small photo (audit E.8).
pub fn crop_most(iw: f32, ih: f32) -> Most {
    Most { w: iw.max(MAX_SIDE as f32), h: ih.max(MAX_SIDE as f32), pixels: (iw * ih).max(crate::new_image::MAX_PIXELS as f32) }
}

/// `w` × `h` no larger than `most`: its sides both by the same factor when the proportions are
/// kept (`keep`), else each alone; its pixels both by the same factor; and whether it was larger.
pub fn capped(size: (f32, f32), most: Most, keep: bool) -> (f32, f32, bool) {
    capped_drag(size, most, keep, (1, 1))
}

/// `capped` for a crop whose sides `sx` and `sy` (-1, 0 or 1 each: left or right, top or bottom)
/// are dragged: over the pixels only the side dragged gives way, both of a corner, so the others
/// stay where they are.
pub fn capped_drag((w, h): (f32, f32), most: Most, keep: bool, (sx, sy): (i8, i8)) -> (f32, f32, bool) {
    let (w, h, sides) = match () {
        _ if w <= most.w && h <= most.h => (w, h, false),
        _ if keep => {
            let k = (most.w / w).min(most.h / h);
            (w * k, h * k, true)
        }
        _ => (w.min(most.w), h.min(most.h), true),
    };
    match (sx != 0, sy != 0) {
        _ if w * h <= most.pixels => (w, h, sides),
        (true, false) if !keep => (most.pixels / h, h, true),
        (false, true) if !keep => (w, most.pixels / w, true),
        _ => {
            let k = (most.pixels / (w * h)).sqrt();
            (w * k, h * k, true)
        }
    }
}

/// An image of `w` × `h` pixels pasted from another program fits in the editor: no side longer
/// than `MAX_SIDE`, and no more pixels than a new image may have (200 megapixels, #295).
pub fn fits(w: usize, h: usize) -> bool {
    w.max(h) <= MAX_SIDE as usize && (w as u64).saturating_mul(h as u64) <= crate::new_image::MAX_PIXELS
}

/// The photo of the document: the original's pixels (upright as read, before the flips and
/// turns) resampled to `w` × `h` with `filter`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Scale {
    pub w: u32,
    pub h: u32,
    pub filter: Filter,
}

#[cfg(test)]
thread_local! {
    /// Photos resampled on this thread (`resample`): the editor's frame asks, a thread aside does it (audit 5.14).
    pub static RESAMPLES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The original resampled as `scale` says, its metadata kept (the sizes in them are set when the
/// file is written, `Original::encode`).
pub fn resample(original: &Original, scale: Scale) -> Original {
    #[cfg(test)]
    RESAMPLES.with(|n| n.set(n.get() + 1));
    original.with_image(original.image.resize_exact(scale.w, scale.h, scale.filter.kind()))
}

/// The photo the document `scale` is drawn on: `original` itself when it is already at that size
/// (the editor passes the photo it shows), otherwise resampled from it.
pub fn at_size(original: &Original, scale: Option<Scale>) -> Cow<'_, Original> {
    match scale {
        Some(s) if (s.w, s.h) != (original.image.width(), original.image.height()) => Cow::Owned(resample(original, s)),
        _ => Cow::Borrowed(original),
    }
}

/// The window's choices. Every size in pixels of the result (the crop), width first.
#[derive(Clone, PartialEq, Debug)]
pub struct Form {
    /// The result now.
    pub from: (u32, u32),
    /// The size asked.
    pub size: (u32, u32),
    /// Width and height change together.
    pub locked: bool,
    /// The proportions can be unlocked: not on an image turned by a free angle, which would be
    /// slanted.
    pub unlockable: bool,
    /// Typed in percent of the size now instead of pixels.
    pub percent: bool,
    /// The filter chosen; `None`: the one `filter` gives for the size.
    pub chosen: Option<Filter>,
    /// Pixels of the photo per pixel of the result, along the width and the height of the result.
    per_pixel: (f32, f32),
    /// The most pixels the result and the photo may have (`crop_most`).
    most: f64,
    /// The longest side they may have: `MAX_SIDE`, or that of a longer photo.
    side: u32,
}

impl Form {
    /// On a result of `from` pixels; the photo, after the flips and turns, `photo` pixels; `angle`
    /// the free angle.
    pub fn new(from: (u32, u32), crop: &Crop, photo: (f32, f32), angle: f32) -> Form {
        let most = crop_most(photo.0, photo.1);
        Form { from, size: from, locked: true, unlockable: angle == 0.0, percent: false, chosen: None, per_pixel: (photo.0 / crop.w, photo.1 / crop.h), most: most.pixels.into(), side: most.w.max(most.h) as u32 }
    }

    /// The same, of a photo whose original has `own` pixels: larger than the limit, or longer, and made
    /// smaller, it goes back to its size.
    pub fn of_original(self, own: (u32, u32)) -> Form {
        // An odd side halved and doubled is a pixel longer.
        Form { most: self.most.max((f64::from(own.0) + 1.0) * (f64::from(own.1) + 1.0)), side: self.side.max(own.0).max(own.1), ..self }
    }

    /// The longest side the result may have.
    pub fn most_side(&self) -> u32 {
        self.side
    }

    /// The most megapixels in all, as the window says them.
    pub fn most_megapixels(&self) -> u64 {
        (self.most / 1e6) as u64
    }

    pub fn set_width(&mut self, w: u32) {
        self.size.0 = w.clamp(1, self.side * 4);
        if self.locked {
            self.size.1 = batch::target(self.from.0, self.from.1, Size::Fit(self.size.0, u32::MAX), true).1;
        }
    }

    pub fn set_height(&mut self, h: u32) {
        self.size.1 = h.clamp(1, self.side * 4);
        if self.locked {
            self.size.0 = batch::target(self.from.0, self.from.1, Size::Fit(u32::MAX, self.size.1), true).0;
        }
    }

    /// The size in percent of the size now, rounded.
    pub fn percents(&self) -> (u32, u32) {
        let p = |a: u32, b: u32| (a as f64 * 100.0 / b as f64).round() as u32;
        (p(self.size.0, self.from.0), p(self.size.1, self.from.1))
    }

    /// `p` percent of the width (`width`) or of the height; both with the proportions locked.
    pub fn set_percent(&mut self, width: bool, p: u32) {
        let (w, h) = batch::target(self.from.0, self.from.1, Size::Percent(p.clamp(1, MAX_PERCENT)), true);
        match () {
            _ if self.locked => self.size = (w, h),
            _ if width => self.size.0 = w,
            _ => self.size.1 = h,
        }
    }

    /// The proportions locked again: the height follows the width.
    pub fn lock(&mut self, locked: bool) {
        self.locked = locked || !self.unlockable;
        if self.locked {
            self.set_width(self.size.0);
        }
    }

    /// The filter used: the one chosen, or Lanczos to make smaller (the sharpest) and Catmull-Rom
    /// (bicubic) to make larger, which rings less around edges.
    pub fn filter(&self) -> Filter {
        let larger = self.size.0 as u64 * self.size.1 as u64 > self.from.0 as u64 * self.from.1 as u64;
        self.chosen.unwrap_or(if larger { Filter::CatmullRom } else { Filter::Lanczos3 })
    }

    /// Why Resize is off, a Fluent id: the size it has, or too large (the result or the photo).
    pub fn why_not(&self) -> Option<&'static str> {
        let result = (self.size.0 as f32, self.size.1 as f32);
        let photo = ((result.0 * self.per_pixel.0).round(), (result.1 * self.per_pixel.1).round());
        // A pixel more as in `of_original`.
        let side = self.side + u32::from(self.side > MAX_SIDE);
        let too_big = |(w, h): (f32, f32)| w.max(h) > side as f32 || f64::from(w) * f64::from(h) > self.most;
        match () {
            _ if self.size == self.from => Some("resize-same"),
            _ if too_big(result) || too_big(photo) => Some("resize-too-big"),
            _ => None,
        }
    }
}

/// `doc` with its result at `out` pixels: the photo, now `photo` pixels upright, resampled with
/// `filter` (back to the original, `original` pixels, it is no longer resampled); the crop and
/// every object scaled with it, the widths of the lines and the letters too.
pub fn resized(doc: &Doc, photo: (u32, u32), original: (u32, u32), out: (u32, u32), filter: Filter) -> Doc {
    let sideways = doc.turn.sideways();
    let turned = |(a, b): (u32, u32)| if sideways { (b, a) } else { (a, b) };
    let (pw, ph) = turned(photo);
    let side = |v: u32, k: f32| ((v as f32 * k).round() as u32).max(1);
    let new = (side(pw, out.0 as f32 / doc.crop.w), side(ph, out.1 as f32 / doc.crop.h));
    // The scale the photo really gets, its sides being whole pixels.
    let (kx, ky) = (new.0 as f32 / pw as f32, new.1 as f32 / ph as f32);
    let c = doc.crop;
    let mut d = doc.clone();
    d.crop = Crop { cx: c.cx * kx, cy: c.cy * ky, w: out.0 as f32, h: out.1 as f32 };
    let long = new.0.max(new.1) as f32;
    for o in &mut d.objects {
        scale_obj(o, kx, ky, long);
    }
    let upright = turned(new);
    d.scale = (upright != original).then_some(Scale { w: upright.0, h: upright.1, filter });
    d
}

/// The object over the same part of the photo scaled by `kx`, `ky`: its points and box, its
/// widths and letters by the mean of the two, in whole pixels within the ranges of the properties
/// bar (which would round them, a step more in the history that Undo had to take first); the
/// previews made again. `long`: the photo's long side, now.
fn scale_obj(o: &mut Obj, kx: f32, ky: f32, long: f32) {
    let k = (kx * ky).sqrt();
    // A lens may have no border (0 stays 0).
    let whole = |v: f32, least: f32| if v > 0.0 { (v * k).round().max(least) } else { v };
    // Steps and stamps are squares, their side the size in the bar.
    let square = if let Shape::Step { area, .. } | Shape::Stamp(area) = &o.shape { Some(area.w) } else { None };
    for p in o.shape.points_mut() {
        *p = Pt::new(p.x * kx, p.y * ky);
    }
    if let Some(a) = o.shape.area_mut() {
        *a = scale_area(*a, kx, ky);
    }
    match &mut o.shape {
        Shape::Text { size, rot, .. } => {
            *size = whole(*size, 4.0);
            *rot = angle(*rot, kx, ky);
        }
        Shape::Filter { filter, amount, preview, .. } => {
            if let (true, Some((lo, hi, _))) = (filter.in_pixels(), filter.amount(long)) {
                *amount = (*amount * k).round().clamp(lo, hi);
            }
            *preview = Preview::default();
        }
        Shape::Lens { preview, .. } | Shape::Highlight { preview, .. } => *preview = Preview::default(),
        _ => {}
    }
    // Texts, as steps and stamps: their size, at least 4 pixels as in the bar.
    o.style.width = whole(o.style.width, if matches!(o.shape, Shape::Text { .. }) { 4.0 } else { 1.0 });
    o.style.letters = whole(o.style.letters, 4.0);
    if let (Some(side), Some(a)) = (square, o.shape.area_mut()) {
        o.style.width = whole(side, 4.0);
        (a.w, a.h) = (o.style.width, o.style.width);
    }
}

/// The box over the same part: its sides along its own angle scaled, as the image under it.
fn scale_area(a: Area, kx: f32, ky: f32) -> Area {
    let (s, c) = a.rot.to_radians().sin_cos();
    let along = |x: f32, y: f32| (x * kx).hypot(y * ky);
    Area { centre: Pt::new(a.centre.x * kx, a.centre.y * ky), w: a.w * along(c, s), h: a.h * along(-s, c), rot: angle(a.rot, kx, ky) }
}

/// An angle (degrees, clockwise) once the image is stretched by `kx`, `ky`: the same with the
/// proportions kept.
fn angle(rot: f32, kx: f32, ky: f32) -> f32 {
    if kx == ky {
        return rot;
    }
    let (s, c) = rot.to_radians().sin_cos();
    (s * ky).atan2(c * kx).to_degrees()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::doc::Style;
    use crate::edit::history::History;
    use crate::transform::Op;

    /// A pasted image fits up to `MAX_SIDE` a side and 200 megapixels in all, as New image: at
    /// 20 000 × 20 000 (1.6 GB) it took seconds and gigabytes to prepare (#295).
    #[test]
    fn pasted_image_limits() {
        assert!(fits(20_000, 10_000));
        assert!(fits(1, 20_000));
        assert!(!fits(20_001, 1));
        assert!(!fits(20_000, 20_000));
        assert!(!fits(14_143, 14_143));
        assert!(fits(14_142, 14_142));
    }

    /// The crop stops at 200 megapixels too, as Paste and New image, not only at 20 000 a side:
    /// two sides dragged far made 20 000 × 20 000 (1.6 GB) of a small photo (audit E.8). A photo
    /// larger than that keeps all of itself.
    #[test]
    fn crop_within_the_pixels() {
        let most = crate::new_image::MAX_PIXELS as f32;
        for keep in [false, true] {
            let (w, h, capped) = capped((20_000.0, 20_000.0), crop_most(1000.0, 800.0), keep);
            assert!(capped && w * h <= most * 1.001, "{w} × {h}, kept proportions {keep}");
            if keep {
                assert!((w - h).abs() < 1.0, "{w} × {h}");
            }
        }
        assert_eq!(capped((25_000.0, 12_000.0), crop_most(25_000.0, 12_000.0), true), (25_000.0, 12_000.0, false));
        assert_eq!(capped((20_000.0, 9_000.0), crop_most(1000.0, 800.0), true), (20_000.0, 9_000.0, false));
    }

    fn rect(x: f32, y: f32, w: f32, h: f32) -> Obj {
        Obj { shape: Shape::Rect(Area { centre: Pt::new(x, y), w, h, rot: 0.0 }), style: Style { width: 4.0, ..Style::default() } }
    }

    /// Width and height follow each other with the proportions locked, in pixels and percent, as
    /// Convert and resize sizes them; unlocked, one alone; locked again, the height follows.
    #[test]
    fn form_sizes() {
        let crop = Crop::centred(400.0, 300.0);
        let mut f = Form::new((400, 300), &crop, (400.0, 300.0), 0.0);
        assert_eq!(f.why_not(), Some("resize-same"));
        f.set_width(200);
        assert_eq!(f.size, (200, 150));
        f.set_height(600);
        assert_eq!((f.size, f.percents()), ((800, 600), (200, 200)));
        f.set_percent(true, 33);
        assert_eq!(f.size, (132, 99));
        assert_eq!(f.why_not(), None);
        f.lock(false);
        f.set_width(100);
        f.set_percent(false, 50);
        assert_eq!(f.size, (100, 150));
        f.lock(true);
        assert_eq!(f.size, (100, 75));
        // Never 0, never past the largest side (the crop is a quarter of the photo here).
        f.set_width(0);
        assert_eq!(f.size, (1, 1));
        let mut f = Form::new((400, 300), &Crop::centred(100.0, 75.0), (400.0, 300.0), 0.0);
        f.set_width(6000);
        assert_eq!(f.why_not(), Some("resize-too-big"));
        // Turned by a free angle the proportions stay locked.
        let mut f = Form::new((400, 300), &crop, (400.0, 300.0), 2.5);
        f.lock(false);
        assert!(f.locked && !f.unlockable);
    }

    /// The result, and the photo under it, no more than 200 megapixels, as the crop, Paste and New
    /// image: 20 000 × 20 000 was taken. A photo larger than that may be any size up to its own.
    #[test]
    fn no_more_pixels_than_a_new_image() {
        let form = |from: (u32, u32), photo: (f32, f32)| Form::new(from, &Crop::centred(from.0 as f32, from.1 as f32), photo, 0.0);
        let mut f = form((2000, 2000), (2000.0, 2000.0));
        f.set_percent(true, MAX_PERCENT);
        assert_eq!((f.size, f.why_not()), ((20_000, 20_000), Some("resize-too-big")));
        f.set_width(14_142);
        assert_eq!(f.why_not(), None);
        // The result small, the photo under it not.
        let mut f = form((200, 200), (2000.0, 2000.0));
        f.set_width(2000);
        assert_eq!((f.size, f.why_not()), ((2000, 2000), Some("resize-too-big")));
        let mut f = form((19_000, 15_000), (19_000.0, 15_000.0));
        f.set_percent(true, 99);
        assert_eq!(f.why_not(), None, "a large photo made smaller");
        f.set_percent(true, 102);
        assert_eq!(f.why_not(), Some("resize-too-big"));
    }

    /// Reading again after the audit 0.80.0, R32.1: a photo of more than 200 megapixels made smaller goes
    /// back to its size, also with odd sides (halved and doubled they are a pixel more), and no further;
    /// the megapixels said are those it may have.
    #[test]
    fn a_large_photo_goes_back_to_its_size() {
        for (own, half, back) in [((19_000, 15_000), (9500, 7500), (19_000, 15_000)), ((19_001, 15_001), (9501, 7501), (19_002, 15_002))] {
            let mut f = Form::new(half, &Crop::centred(half.0 as f32, half.1 as f32), (half.0 as f32, half.1 as f32), 0.0).of_original(own);
            f.set_percent(true, 200);
            assert_eq!((f.size, f.why_not(), f.most_megapixels()), (back, None, 285), "{own:?}");
            f.set_percent(true, 201);
            assert_eq!(f.why_not(), Some("resize-too-big"), "{own:?}");
        }
        let small = Form::new((400, 300), &Crop::centred(400.0, 300.0), (400.0, 300.0), 0.0).of_original((800, 600));
        assert_eq!(small.most_megapixels(), 200);
    }

    /// LATO20: a photo with a side over `MAX_SIDE` (a panorama, a scanned strip) is made smaller, and
    /// goes back to its size, turned on its side too; no further.
    #[test]
    fn a_long_photo_goes_back_to_its_size() {
        for own in [(25_000, 4000), (4000, 25_000), (100_000, 1000)] {
            let form = |now: (u32, u32)| Form::new(now, &Crop::centred(now.0 as f32, now.1 as f32), (now.0 as f32, now.1 as f32), 0.0).of_original(own);
            let mut f = form(own);
            assert_eq!(f.most_side(), own.0.max(own.1), "what the window says");
            f.set_percent(true, 90);
            assert_eq!(f.why_not(), None, "{own:?} made a little smaller");
            for half in [(own.0 / 2, own.1 / 2), (own.1 / 2, own.0 / 2)] {
                let mut f = form(half);
                f.set_percent(true, 200);
                assert_eq!((f.size, f.why_not()), ((half.0 * 2, half.1 * 2), None), "{own:?}");
                f.set_width(half.0 * 2);
                assert_eq!((f.size, f.why_not()), ((half.0 * 2, half.1 * 2), None), "{own:?}, typed in pixels");
                f.set_percent(true, 201);
                assert_eq!(f.why_not(), Some("resize-too-big"), "{own:?}");
            }
        }
        let odd = Form::new((12_501, 2001), &Crop::centred(12_501.0, 2001.0), (12_501.0, 2001.0), 0.0).of_original((25_001, 4001));
        let odd = Form { size: (25_002, 4002), ..odd };
        assert_eq!(odd.why_not(), None, "an odd side halved and doubled");
    }

    /// Steps and stamps stay square, and as large as the bar says, with the proportions not kept.
    #[test]
    fn steps_and_stamps_stay_square() {
        let area = Area { centre: Pt::new(10.0, 10.0), w: 40.0, h: 40.0, rot: 0.0 };
        let mut doc = Doc::new(400, 300, None);
        doc.objects = [Shape::Step { area, n: 1 }, Shape::Stamp(area)].map(|shape| Obj { shape, style: Style { width: 40.0, ..Style::default() } }).into();
        for o in resized(&doc, (400, 300), (400, 300), (200, 300), Filter::Lanczos3).objects {
            let a = *o.shape.area().unwrap();
            assert_eq!((a.w, a.h, o.style.width), (28.0, 28.0, 28.0), "{:?}", o.shape);
        }
    }

    /// Lanczos to make smaller, Catmull-Rom to make larger, unless one is chosen.
    #[test]
    fn filter_for_the_size() {
        let mut f = Form::new((400, 300), &Crop::centred(400.0, 300.0), (400.0, 300.0), 0.0);
        f.set_width(200);
        assert_eq!(f.filter(), Filter::Lanczos3);
        f.set_width(800);
        assert_eq!(f.filter(), Filter::CatmullRom);
        f.chosen = Some(Filter::Nearest);
        assert_eq!(f.filter(), Filter::Nearest);
    }

    /// Halved: the photo, the crop and what is drawn, the lines' widths too; back to the size of
    /// the original it is no longer resampled. Undo takes it back in one step.
    #[test]
    fn halved_with_the_objects() {
        let mut doc = Doc::new(400, 300, None);
        doc.crop = Crop { cx: 20.0, cy: -10.0, w: 200.0, h: 100.0 };
        doc.objects.push(rect(40.0, 20.0, 60.0, 30.0));
        doc.objects.push(Obj { shape: Shape::Line(Pt::new(-100.0, 50.0), Pt::new(100.0, -50.0), None), style: Style::default() });
        let mut h = History::new(doc.clone());
        let half = resized(&doc, (400, 300), (400, 300), (100, 50), Filter::Lanczos3);
        assert_eq!(half.scale, Some(Scale { w: 200, h: 150, filter: Filter::Lanczos3 }));
        assert_eq!(half.crop, Crop { cx: 10.0, cy: -5.0, w: 100.0, h: 50.0 });
        assert_eq!(half.objects[0].shape, Shape::Rect(Area { centre: Pt::new(20.0, 10.0), w: 30.0, h: 15.0, rot: 0.0 }));
        assert_eq!(half.objects[0].style.width, 2.0);
        assert_eq!(half.objects[1].shape, Shape::Line(Pt::new(-50.0, 25.0), Pt::new(50.0, -25.0), None));
        // Whole pixels, as the properties bar shows them: 12 by 0.5003 is 6, not 6.0037.
        let mut odd = Doc::new(1749, 3000, None);
        odd.objects.push(Obj { style: Style { width: 12.0, ..Style::default() }, ..rect(0.0, 0.0, 10.0, 10.0) });
        let odd = resized(&odd, (1749, 3000), (1749, 3000), (875, 1501), Filter::Lanczos3);
        assert_eq!(odd.objects[0].style.width, 6.0);
        h.push(half.clone());
        h.undo();
        assert_eq!(*h.doc(), doc);
        h.redo();
        assert_eq!(*h.doc(), half);
        let back = resized(&half, (200, 150), (400, 300), (200, 100), Filter::CatmullRom);
        assert_eq!((back.scale, back.crop, back.objects.clone()), (None, doc.crop, doc.objects.clone()));
    }

    /// Turned a quarter, stretched along the result's width: the photo, upright, along its height.
    /// A box at an angle keeps covering the same part.
    #[test]
    fn stretched_after_a_turn() {
        let mut doc = Doc::new(300, 200, None);
        doc.turned(Op::Cw);
        doc.objects.push(Obj { shape: Shape::Cover(Area { centre: Pt::new(0.0, 0.0), w: 40.0, h: 10.0, rot: 90.0 }), style: Style::default() });
        let wide = resized(&doc, (300, 200), (300, 200), (400, 300), Filter::Bilinear);
        assert_eq!(wide.scale, Some(Scale { w: 300, h: 400, filter: Filter::Bilinear }));
        assert_eq!((wide.crop.w, wide.crop.h), (400.0, 300.0));
        let Shape::Cover(a) = wide.objects[0].shape else { panic!() };
        // Upright in the result: its 40 pixels along the height, which did not change.
        assert!((a.w - 40.0).abs() < 1e-3 && (a.h - 20.0).abs() < 1e-3 && (a.rot - 90.0).abs() < 1e-3, "{a:?}");
    }

    /// The photo resampled from the original: its new size, its metadata still there; already at
    /// the size asked, it is not resampled again.
    #[test]
    fn photo_at_size() {
        let img = image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(40, 20, image::Rgb([9, 99, 199])));
        let jpeg = Original::with_meta(img, &[]).encode(&crate::encode::Options::default()).unwrap();
        let original = Original::with_meta(crate::decode::decode_full(&jpeg, "a.jpg").unwrap(), &jpeg);
        let s = Scale { w: 10, h: 5, filter: Filter::Nearest };
        let small = at_size(&original, Some(s));
        assert!(matches!(small, Cow::Owned(_)));
        assert_eq!((small.image.width(), small.image.height()), (10, 5));
        assert!(matches!(at_size(&small, Some(s)), Cow::Borrowed(_)));
        assert!(matches!(at_size(&original, None), Cow::Borrowed(_)));
    }
}
