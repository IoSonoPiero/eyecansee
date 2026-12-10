//! Rotate and crop on the canvas: the crop's frame over the image, outside it darkened, and the
//! mouse on it (a side or corner resizes, inside moves the crop, outside the view, Straighten's
//! line). Moved from `canvas.rs` on 2026-12-10.

use eframe::egui::{self, Color32, CursorIcon, Pos2, Rect, Vec2};

use super::canvas::{View, handle, outside, wheel};
use super::{Follow, GRAB, Grab, Window};
use crate::rotate::{self, Crop};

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
}

/// The corners, and the middle of the sides when the proportions are free.
fn sides(fixed: bool) -> Vec<(i8, i8)> {
    let mut v = vec![(-1, -1), (1, -1), (1, 1), (-1, 1)];
    if !fixed {
        v.extend([(0, -1), (1, 0), (0, 1), (-1, 0)]);
    }
    v
}

/// What is under the pointer at `p`.
fn grab_at(w: &Window, view: &View, p: Pos2) -> Grab {
    if w.straighten {
        return Grab::Line;
    }
    let cr = view.crop(w.doc.crop);
    for (sx, sy) in sides(w.ratio().is_some()) {
        let h = cr.center() + egui::vec2(sx as f32 * cr.width(), sy as f32 * cr.height()) / 2.0;
        if h.distance(p) <= GRAB {
            return Grab::Side(sx, sy);
        }
    }
    if cr.contains(p) { Grab::Move } else { Grab::Pan }
}

/// Rotate and crop: dragging, the wheel and the double click on the canvas.
pub(super) fn mouse(ui: &egui::Ui, w: &mut Window, response: &egui::Response, view: &View, rect: Rect) {
    if let Some(p) = response.hover_pos() {
        let icon = match w.drag.map_or_else(|| grab_at(w, view, p), |d| d.0) {
            Grab::Side(sx, sy) if sx == sy => CursorIcon::ResizeNwSe,
            Grab::Side(sx, sy) if sx == -sy => CursorIcon::ResizeNeSw,
            Grab::Side(0, _) => CursorIcon::ResizeVertical,
            Grab::Side(..) => CursorIcon::ResizeHorizontal,
            Grab::Move => CursorIcon::Move,
            Grab::Line => CursorIcon::Crosshair,
            Grab::Pan if w.drag.is_some() => CursorIcon::Grabbing,
            Grab::Pan => CursorIcon::Grab,
        };
        ui.ctx().set_cursor_icon(icon);
    }
    if response.double_clicked() {
        w.view = None;
    }
    // Where the button went down: egui starts a drag only once the pointer has moved a few
    // pixels, and taken there a corner pulled inwards was already "inside" and moved the crop.
    if response.drag_started()
        && let Some(p) = ui.input(|i| i.pointer.press_origin()).or(response.interact_pointer_pos())
    {
        w.drag = Some((grab_at(w, view, p), w.doc.crop, (view.at, view.k), p));
    }
    if response.drag_stopped() {
        // The line drawn becomes level (or upright), and Straighten turns itself off.
        if let (Some((Grab::Line, .., from)), Some(to)) = (w.drag, w.line_end.take()) {
            w.doc.angle = rotate::straightened(w.doc.angle, to.x - from.x, to.y - from.y);
            w.straighten = false;
            w.refit();
        }
        w.drag = None;
    }
    if let (Some((grab, start, (at, k), from)), Some(p)) = (w.drag, response.interact_pointer_pos()) {
        let moved = (p - from) / k;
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
        }
    }
    if response.hovered() {
        wheel(ui, w, view, rect, true);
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
}
