//! Rotate and crop on the canvas: the crop's frame over the image, outside it darkened, and the
//! mouse on it (a side or corner resizes, inside moves the crop, outside the view, Straighten's
//! line, and since 2026-12-10 what turns the image: the round handle above the crop and the band
//! just outside its corners, as in Photoshop and Lightroom). Moved from `canvas.rs` on 2026-12-10.

use eframe::egui::{self, Color32, CursorIcon, Pos2, Rect, Vec2};

use super::canvas::{View, handle, knob, outside, wheel};
use super::{Follow, GRAB, Grab, Window};
use crate::edit::turn::{SNAP, normal};
use crate::input_hook::{at_release, dragged_to};
use crate::rotate::{self, Crop};

/// How far from a corner of the crop, outside it, the pointer turns the image: points of the
/// screen, whatever the zoom.
const BAND: f32 = 32.0;
/// The round handle's radius, in points (as an object's, `canvas::knob`).
const KNOB: f32 = 5.5;

/// Rotate and crop: outside the crop darkened, the thirds, the Straighten line, the handles.
pub(super) fn crop_overlay(painter: &egui::Painter, w: &Window, rect: Rect, cr: Rect) {
    // Outside the crop darkened, as in the photo editors.
    let shade = Color32::from_black_alpha(150);
    for r in outside(rect, cr) {
        painter.rect_filled(r, 0.0, shade);
    }
    // Thirds, to line up the horizon or the subject.
    let line = egui::Stroke::new(1.0, Color32::from_white_alpha(90));
    for i in 1..3 {
        let f = i as f32 / 3.0;
        painter.line_segment([egui::pos2(cr.min.x + cr.width() * f, cr.min.y), egui::pos2(cr.min.x + cr.width() * f, cr.max.y)], line);
        painter.line_segment([egui::pos2(cr.min.x, cr.min.y + cr.height() * f), egui::pos2(cr.max.x, cr.min.y + cr.height() * f)], line);
    }
    painter.rect_stroke(cr, 0.0, egui::Stroke::new(1.5, Color32::WHITE), egui::StrokeKind::Middle);
    if let (Some((Grab::Line, .., from)), Some(to)) = (w.drag, w.line_end) {
        painter.line_segment([from, to], egui::Stroke::new(3.0, Color32::from_black_alpha(160)));
        painter.line_segment([from, to], egui::Stroke::new(1.5, Color32::from_rgb(0xFF, 0xD5, 0x4F)));
    }
    for (sx, sy) in sides(w.ratio().is_some()) {
        let p = cr.center() + egui::vec2(sx as f32 * cr.width(), sy as f32 * cr.height()) / 2.0;
        handle(painter, p);
    }
    if !w.straighten {
        let (at, foot) = knob_at(cr, rect);
        // Dragged, it goes round with the image, under the pointer.
        let turned = match w.drag {
            Some((Grab::Turn { corner: None, from }, ..)) => w.doc.angle - from,
            _ => 0.0,
        };
        let round = |q: Pos2| {
            let (s, c) = turned.to_radians().sin_cos();
            let d = q - cr.center();
            cr.center() + egui::vec2(d.x * c - d.y * s, d.x * s + d.y * c)
        };
        knob(painter, round(foot), round(at));
    }
}

/// The round handle that turns the image and the foot of its stem, in the middle of the top side
/// of the crop `cr`: above it, or inside it when the canvas `rect` has no room above.
fn knob_at(cr: Rect, rect: Rect) -> (Pos2, Pos2) {
    let foot = egui::pos2(cr.center().x, cr.min.y);
    let above = foot - egui::vec2(0.0, super::patch::REACH);
    if above.y - KNOB - 2.0 >= rect.min.y { (above, foot) } else { (foot + egui::vec2(0.0, super::patch::REACH), foot) }
}

/// The corners, and the middle of the sides when the proportions are free.
fn sides(fixed: bool) -> Vec<(i8, i8)> {
    let mut v = vec![(-1, -1), (1, -1), (1, 1), (-1, 1)];
    if !fixed {
        v.extend([(0, -1), (1, 0), (0, 1), (-1, 0)]);
    }
    v
}

/// What a drag from `p` takes, the first that is within reach: a side or corner of the crop `cr`
/// (it resizes), the round handle at `knob` (it turns the image), the band just outside a corner
/// (it turns the image too), the inside of the crop (it moves), or the view outside it. `fixed`:
/// the proportions kept, the corners alone. `from` of a turn is set when the drag starts.
fn grab_at(cr: Rect, knob: Pos2, fixed: bool, p: Pos2) -> Grab {
    let corner = |(sx, sy): (i8, i8)| cr.center() + egui::vec2(sx as f32 * cr.width(), sy as f32 * cr.height()) / 2.0;
    if let Some((sx, sy)) = sides(fixed).into_iter().find(|&s| corner(s).distance(p) <= GRAB) {
        return Grab::Side(sx, sy);
    }
    if knob.distance(p) <= GRAB {
        return Grab::Turn { corner: None, from: 0.0 };
    }
    if cr.contains(p) {
        return Grab::Move;
    }
    match sides(true).into_iter().find(|&s| corner(s).distance(p) <= BAND) {
        Some(c) => Grab::Turn { corner: Some(c), from: 0.0 },
        None => Grab::Pan,
    }
}

/// What is under the pointer at `p` on the canvas `rect`: Straighten's line while it is on.
fn grab(w: &Window, view: &View, rect: Rect, p: Pos2) -> Grab {
    if w.straighten {
        return Grab::Line;
    }
    let cr = view.crop(w.doc.crop);
    match grab_at(cr, knob_at(cr, rect).0, w.ratio().is_some(), p) {
        Grab::Turn { corner, .. } => Grab::Turn { corner, from: w.doc.angle },
        g => g,
    }
}

/// The angle once the pointer went from `press` to `now` round `pivot` (the middle of the crop):
/// `from` turned as much as the pointer turned round it, clockwise as on the screen; by tenths of
/// a degree as the slider, by 15° on the image with `snap` (Shift).
fn turned_angle(from: f32, pivot: Pos2, press: Pos2, now: Pos2, snap: bool) -> f32 {
    let towards = |p: Pos2| (p.y - pivot.y).atan2(p.x - pivot.x).to_degrees();
    let a = from + normal(towards(now) - towards(press));
    if snap { (a / SNAP).round() * SNAP } else { (a * 10.0).round() / 10.0 }
}

/// The pointer's look at `p`: what a drag would take there, or is taking.
fn pointer_look(ui: &egui::Ui, w: &Window, view: &View, rect: Rect, p: Pos2) {
    let dragging = w.drag.is_some();
    let icon = match w.drag.map_or_else(|| grab(w, view, rect, p), |d| d.0) {
        Grab::Side(sx, sy) if sx == sy => CursorIcon::ResizeNwSe,
        Grab::Side(sx, sy) if sx == -sy => CursorIcon::ResizeNeSw,
        Grab::Side(0, _) => CursorIcon::ResizeVertical,
        Grab::Side(..) => CursorIcon::ResizeHorizontal,
        Grab::Move => CursorIcon::Move,
        Grab::Line => CursorIcon::Crosshair,
        Grab::Pan | Grab::Turn { corner: None, .. } if dragging => CursorIcon::Grabbing,
        Grab::Pan | Grab::Turn { corner: None, .. } => CursorIcon::Grab,
        // egui has no pointer for turning: the system's hidden, a curved arrow drawn instead.
        Grab::Turn { corner: Some(c), .. } => {
            turn_pointer(ui.ctx(), p, c);
            CursorIcon::None
        }
    };
    ui.ctx().set_cursor_icon(icon);
}

/// The pointer that turns the image, at `p` by the corner (`sx`, `sy`) of the crop: an arrow bent
/// round the corner with a head at each end, white edged in black, over everything (it follows
/// the pointer off the canvas during a drag).
fn turn_pointer(ctx: &egui::Context, p: Pos2, (sx, sy): (i8, i8)) {
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::unique("crop-turn-pointer")));
    let out = egui::vec2(sx as f32, sy as f32).normalized();
    let (centre, r, mid) = (p - out * 6.0, 10.0, out.y.atan2(out.x));
    let at = |t: f32| centre + r * egui::vec2(t.cos(), t.sin());
    let arc: Vec<Pos2> = (0..=12).map(|i| at(mid - 0.9 + 1.8 * i as f32 / 12.0)).collect();
    let head = |t: f32, way: f32| {
        let (along, across) = (way * egui::vec2(-t.sin(), t.cos()), egui::vec2(t.cos(), t.sin()));
        vec![at(t) + along * 5.0, at(t) - along * 1.0 + across * 4.5, at(t) - along * 1.0 - across * 4.5]
    };
    for (width, colour) in [(4.0, Color32::BLACK), (2.0, Color32::WHITE)] {
        painter.add(egui::Shape::line(arc.clone(), egui::Stroke::new(width, colour)));
    }
    for points in [head(mid - 0.9, -1.0), head(mid + 0.9, 1.0)] {
        painter.add(egui::Shape::convex_polygon(points, Color32::WHITE, egui::Stroke::new(1.0, Color32::BLACK)));
    }
}

/// Rotate and crop: dragging, the wheel and the double click on the canvas.
pub(super) fn mouse(ui: &egui::Ui, w: &mut Window, response: &egui::Response, view: &View, rect: Rect) {
    // During a drag the pointer may leave the canvas: its look still says what the drag does.
    if let Some(p) = response.hover_pos().or_else(|| w.drag.and_then(|_| ui.input(|i| i.pointer.latest_pos()))) {
        pointer_look(ui, w, view, rect, p);
    }
    if response.double_clicked() {
        w.view = None;
    }
    // Where the button went down: egui starts a drag only once the pointer has moved a few
    // pixels, and taken there a corner pulled inwards was already "inside" and moved the crop.
    if response.drag_started()
        && let Some(p) = ui.input(|i| i.pointer.press_origin()).or(response.interact_pointer_pos())
    {
        w.drag = Some((grab(w, view, rect, p), w.doc.crop, (view.at, view.k), p));
    }
    // Before the end of the drag: its last move may come in one frame with the button let go.
    if let Some(p) = dragged_to(ui, response) {
        dragged(w, view, p, ui.input(at_release).shift);
    }
    if response.drag_stopped() {
        // The line drawn becomes level (or upright), and Straighten turns itself off.
        if let (Some((Grab::Line, .., from)), Some(to)) = (w.drag, w.line_end.take()) {
            w.set_angle(rotate::straightened(w.doc.angle, to.x - from.x, to.y - from.y));
            w.straighten = false;
        }
        w.drag = None;
    }
    if response.hovered() {
        wheel(ui, w, view, rect, true);
    }
}

/// The drag under way, the pointer now at `p` (`snap`: Shift held).
fn dragged(w: &mut Window, view: &View, p: Pos2, snap: bool) {
    let Some((grab, start, (at, k), press)) = w.drag else { return };
    let moved = (p - press) / k;
    match grab {
        Grab::Pan => w.view = Some((at - moved, k)),
        Grab::Line => w.line_end = Some(p),
        Grab::Move => {
            w.doc.crop = Crop { cx: start.cx + moved.x, cy: start.cy + moved.y, ..start };
            w.follow = Follow::Manual;
        }
        Grab::Side(sx, sy) => {
            let capped;
            (w.doc.crop, capped) = resized(start, sx, sy, view.image(p), w.ratio(), w.crop_most());
            w.crop_capped |= capped;
            w.follow = Follow::Manual;
        }
        // Round the middle of the crop as it was on the screen when the drag started.
        Grab::Turn { from, .. } => {
            let pivot = View { centre: view.centre, at, k }.crop(start).center();
            w.set_angle(turned_angle(from, pivot, press, p, snap));
        }
    }
}

/// `start` with the side or corner (`sx`, `sy`) moved to `p`, the opposite one staying where it
/// was; with `ratio`, the proportions kept (only corners then). At least a pixel, at most `most`
/// (`resize::crop_most`), and whether it stopped there.
fn resized(start: Crop, sx: i8, sy: i8, p: Vec2, ratio: Option<f32>, most: crate::edit::resize::Most) -> (Crop, bool) {
    let (mut l, mut r) = (start.cx - start.w / 2.0, start.cx + start.w / 2.0);
    let (mut t, mut b) = (start.cy - start.h / 2.0, start.cy + start.h / 2.0);
    match sx {
        1 => r = p.x.max(l + 1.0),
        -1 => l = p.x.min(r - 1.0),
        _ => {}
    }
    match sy {
        1 => b = p.y.max(t + 1.0),
        -1 => t = p.y.min(b - 1.0),
        _ => {}
    }
    let (mut w, mut h) = (r - l, b - t);
    if let Some(ratio) = ratio {
        if w / h > ratio { h = w / ratio } else { w = h * ratio }
    }
    let (w, h, capped) = crate::edit::resize::capped_drag((w, h), most, ratio.is_some(), (sx, sy));
    if ratio.is_some() || capped {
        if sx == 1 { r = l + w } else { l = r - w }
        if sy == 1 { b = t + h } else { t = b - h }
    }
    (Crop { cx: (l + r) / 2.0, cy: (t + b) / 2.0, w: r - l, h: b - t }, capped)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit_page::Tool;

    #[test]
    fn resize() {
        let start = Crop::centred(100.0, 50.0);
        // Right side out by 20: the left one stays.
        let most = crate::edit::resize::crop_most(100.0, 50.0);
        assert_eq!(resized(start, 1, 0, egui::vec2(70.0, 0.0), None, most), (Crop { cx: 10.0, cy: 0.0, w: 120.0, h: 50.0 }, false));
        // Top left corner with 1:1: square, the bottom right corner stays.
        let (sq, _) = resized(start, -1, -1, egui::vec2(-40.0, -40.0), Some(1.0), most);
        assert_eq!((sq.w, sq.h, sq.cx + sq.w / 2.0, sq.cy + sq.h / 2.0), (90.0, 90.0, 50.0, 25.0));
        // Past the opposite side: a pixel wide, not turned inside out.
        assert_eq!(resized(start, 1, 0, egui::vec2(-500.0, 0.0), None, most).0.w, 1.0);
    }

    /// At 200 megapixels in all the side dragged stops, the others stay where they are; a corner
    /// keeps the proportions it has, without jumping from wide to tall (audit E.8).
    #[test]
    fn crop_drag_within_the_pixels() {
        let most = crate::edit::resize::crop_most(20_000.0, 5_000.0);
        let start = Crop::centred(20_000.0, 5_000.0);
        let (down, capped) = resized(start, 0, 1, egui::vec2(0.0, 12_500.0), None, most);
        assert!(capped);
        assert_eq!((down.cx - down.w / 2.0, down.cy - down.h / 2.0, down.w), (-10_000.0, -2_500.0, 20_000.0), "only the bottom moves");
        assert!((down.h - 10_000.0).abs() < 1.0, "{down:?}");
        let start = Crop::centred(100.0, 50.0);
        let most = crate::edit::resize::crop_most(100.0, 50.0);
        for p in [egui::vec2(19_999.0, 19_999.0), egui::vec2(20_000.0, 19_999.0)] {
            let (corner, _) = resized(start, 1, 1, p, None, most);
            assert!(corner.w * corner.h <= most.pixels * 1.001 && (corner.w - corner.h).abs() < 2.0, "{corner:?}");
            assert_eq!((corner.cx - corner.w / 2.0, corner.cy - corner.h / 2.0), (-50.0, -25.0), "the top left corner stays");
        }
    }

    /// The crop stops at the largest side (20 000 pixels, or the photo's own side when it is
    /// larger): a side dragged far with the view zoomed out, or the whole of a straightened image,
    /// made a result of tens of thousands of pixels a side, which ran out of memory at Save or
    /// Copy (audit 5.10).
    #[test]
    fn crop_within_the_limit() {
        use crate::edit::doc::Doc;
        let max = crate::edit::resize::MAX_SIDE as f32;
        let start = Crop::centred(100.0, 50.0);
        let (far, capped) = resized(start, 1, 0, egui::vec2(60_000.0, 0.0), None, crate::edit::resize::crop_most(100.0, 50.0));
        assert!(capped);
        assert_eq!((far.w, far.h, far.cx - far.w / 2.0), (max, 50.0, -50.0), "the left side stays");
        let (both, _) = resized(start, -1, -1, egui::vec2(-90_000.0, -90_000.0), Some(2.0), crate::edit::resize::crop_most(100.0, 50.0));
        assert!(both.w <= max && both.h <= max && (both.w / both.h - 2.0).abs() < 1e-3, "{both:?}");
        assert_eq!((both.cx + both.w / 2.0, both.cy + both.h / 2.0), (50.0, 25.0), "the bottom right corner stays");
        // All of a photo of 20 000 × 2000 straightened by 10°: 20 043 across.
        let tex = egui::Context::default().load_texture("t", egui::ColorImage::filled([1, 1], egui::Color32::WHITE), Default::default());
        let mut w = Window::new("p/a.png".into(), Default::default(), Tool::Select);
        let photo = |w: &mut Window, iw, ih| {
            let image = std::sync::Arc::new(crate::encode::Original::with_meta(image::DynamicImage::ImageLuma8(image::GrayImage::new(iw, ih)), &[]));
            w.original = Some(Ok((image, tex.clone().into(), 0)));
            w.doc = Doc::new(iw, ih, None);
        };
        photo(&mut w, 20_000, 2_000);
        (w.follow, w.doc.angle) = (Follow::Whole, 10.0);
        w.refit();
        assert!(w.doc.crop.w <= max && w.doc.crop.h <= max, "{:?}", w.doc.crop);
        assert!(std::mem::take(&mut w.crop_capped), "the status bar says it");
        // A photo larger than that keeps all of itself.
        photo(&mut w, 21_000, 10);
        (w.follow, w.doc.angle) = (Follow::Whole, 0.0);
        w.refit();
        assert_eq!(w.doc.crop.pixels(), (21_000, 10));
        assert!(!w.crop_capped);
    }

    /// Who takes a drag in Rotate and crop: a corner or side first (also within the band), then
    /// the round handle, then the band just outside a corner (32 points, at any zoom), then the
    /// inside of the crop, then the view. With the proportions fixed the middle of a side is not
    /// a handle.
    #[test]
    fn who_takes_the_drag() {
        let cr = Rect::from_min_max(egui::pos2(100.0, 100.0), egui::pos2(300.0, 250.0));
        let knob = egui::pos2(200.0, 76.0);
        let at = |x: f32, y: f32| grab_at(cr, knob, false, egui::pos2(x, y));
        let turn = |corner| Grab::Turn { corner, from: 0.0 };
        assert!(at(105.0, 95.0) == Grab::Side(-1, -1) && at(200.0, 110.0) == Grab::Side(0, -1));
        assert!(at(200.0, 76.0) == turn(None) && at(208.0, 70.0) == turn(None));
        // Beyond the corner's reach, within 32 points of it, outside: the band.
        assert!(at(85.0, 85.0) == turn(Some((-1, -1))) && at(320.0, 260.0) == turn(Some((1, 1))));
        assert!(at(300.0, 70.0) == turn(Some((1, -1))) && at(70.0, 250.0) == turn(Some((-1, 1))));
        // Past the band, or inside the crop by a corner: the view, the crop moved.
        assert!(at(70.0, 70.0) == Grab::Pan && at(200.0, 40.0) == Grab::Pan);
        assert!(at(120.0, 120.0) == Grab::Move);
        assert!(grab_at(cr, knob, true, egui::pos2(200.0, 104.0)) == Grab::Move, "no side handle with fixed proportions");
        // The handle inside the crop, on a small one: it still comes before moving the crop.
        let small = Rect::from_min_max(egui::pos2(100.0, 0.0), egui::pos2(200.0, 60.0));
        let (inside, foot) = knob_at(small, Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(400.0, 400.0)));
        assert!(inside.y > foot.y && small.contains(inside), "{inside:?}");
        assert!(grab_at(small, inside, false, inside) == turn(None));
        // With room above, above.
        let (above, foot) = knob_at(cr, Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(400.0, 400.0)));
        assert!(above == egui::pos2(200.0, 100.0 - super::super::patch::REACH) && foot == egui::pos2(200.0, 100.0));
    }

    /// The angle follows the pointer round the middle of the crop, clockwise as on the screen,
    /// whatever it was when the drag started; by tenths of a degree, by 15° on the image with
    /// Shift; past 180 it goes on from -180 (the slider's range is `set_angle`'s).
    #[test]
    fn the_pointer_turns_the_image() {
        let c = egui::pos2(0.0, 0.0);
        let near = |a: f32, b: f32| (a - b).abs() < 1e-3;
        // A quarter turn clockwise, from above to the right.
        assert!(near(turned_angle(0.0, c, egui::pos2(0.0, -50.0), egui::pos2(50.0, 0.0), false), 90.0));
        assert!(near(turned_angle(5.0, c, egui::pos2(0.0, -50.0), egui::pos2(-50.0, 0.0), false), -85.0));
        // From beside a corner: as much as the pointer went round, not where it is.
        let d = |deg: f32| egui::pos2(80.0 * deg.to_radians().cos(), 80.0 * deg.to_radians().sin());
        assert!(near(turned_angle(2.0, c, d(-140.0), d(-130.0), false), 12.0));
        assert!(near(turned_angle(2.0, c, d(-140.0), d(-129.97), false), 12.0), "by tenths");
        // Shift: the image's angle by 15°.
        assert!(near(turned_angle(2.0, c, d(-140.0), d(-130.0), true), 15.0));
        assert!(near(turned_angle(2.0, c, d(-140.0), d(-133.0), true), 15.0));
        assert!(near(turned_angle(2.0, c, d(-140.0), d(-135.0), true), 0.0));
        // Across the left side, where the direction jumps from 180 to -180: no jump.
        assert!(near(turned_angle(0.0, c, d(170.0), d(-170.0), false), 20.0));
    }

    /// A drag that turns the image: the slider's angle follows it, the crop is made again, and
    /// once let go it is one step of the history, which Undo takes back whole.
    #[test]
    fn a_turn_is_one_step() {
        use crate::edit::history::History;
        let mut w = photo_page();
        let start = (w.doc.angle, w.doc.crop);
        let mut history = History::new(w.doc.clone());
        let view = View { centre: egui::pos2(400.0, 300.0), at: Vec2::ZERO, k: 4.0 };
        let press = egui::pos2(400.0, 100.0);
        w.drag = Some((Grab::Turn { corner: None, from: 0.0 }, w.doc.crop, (view.at, view.k), press));
        for x in [420.0, 460.0, 520.0] {
            dragged(&mut w, &view, egui::pos2(x, 100.0), false);
        }
        let turned = (520.0f32 - 400.0).atan2(200.0).to_degrees();
        assert!((w.doc.angle - (turned * 10.0).round() / 10.0).abs() < 1e-3, "{}", w.doc.angle);
        assert!(w.doc.crop != start.1, "the crop follows the angle");
        w.drag = None;
        history.push_if_changed(&w.doc);
        history.undo();
        assert!(!history.can_undo());
        assert_eq!((history.doc().angle, history.doc().crop), start);
    }

    /// A page with a 64 × 48 photo read, in Rotate and crop.
    fn photo_page() -> Window {
        let mut w = Window::new("p/a.png".into(), Default::default(), Tool::Crop);
        let tex = egui::Context::default().load_texture("t", egui::ColorImage::filled([1, 1], egui::Color32::WHITE), Default::default());
        let image = std::sync::Arc::new(crate::encode::Original::with_meta(image::DynamicImage::ImageLuma8(image::GrayImage::new(64, 48)), &[]));
        w.original = Some(Ok((image, tex.into(), 0)));
        w.doc = crate::edit::doc::Doc::new(64, 48, None);
        w
    }

}
