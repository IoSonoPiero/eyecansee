//! Drawing an image turned and zoomed, shared by the viewer and the "Save in another format" page.

use eframe::egui::{self, TextureHandle};

use crate::mipmap::Picture;
use crate::transform::Turn;

/// `tex` drawn in `rect` at `scale` screen pixels per image pixel, around `pan` (the centre of the
/// view, in image pixels). `pan` is kept inside the image; a side smaller than the view stays centred.
/// `turn`: flipped and turned as in the viewer (sizes and `pan` are those of the turned image).
/// Returns where the image went and which part of it (0 to 1).
pub fn paint_zoomed(painter: &egui::Painter, rect: egui::Rect, tex: &Picture, scale: f32, pan: &mut egui::Vec2, turn: Turn) -> (egui::Rect, egui::Rect) {
    let (dest, uv) = zoomed_place(painter.ctx().pixels_per_point(), rect, turned_size(tex, turn), scale, pan);
    paint_turned(painter, tex, dest, uv, turn);
    (dest, uv)
}

/// Where `paint_zoomed` draws an image of the size `t`, and which part of it, without drawing it.
pub fn zoomed_place(ppp: f32, rect: egui::Rect, t: egui::Vec2, scale: f32, pan: &mut egui::Vec2) -> (egui::Rect, egui::Rect) {
    let (kept, min, max) = crate::zoom::shown((rect.size() * ppp).into(), t.into(), scale, (*pan).into());
    let (min, max): (egui::Vec2, egui::Vec2) = (min.into(), max.into());
    *pan = kept.into();
    let dest = egui::Rect::from_center_size(rect.center() + ((min + max) / 2.0 - *pan) * scale / ppp, (max - min) * scale / ppp);
    let uv = egui::Rect::from_min_max((min / t).to_pos2(), (max / t).to_pos2());
    (dest, uv)
}

pub fn turned_size(tex: &TextureHandle, turn: Turn) -> egui::Vec2 {
    let t = tex.resolution_vec2();
    if turn.sideways() { egui::vec2(t.y, t.x) } else { t }
}

/// The part `uv` of the turned image (0 to 1 on each side) in `dest`: each corner takes the
/// texture point it comes from, so the GPU turns it.
pub fn paint_turned(painter: &egui::Painter, tex: &Picture, dest: egui::Rect, uv: egui::Rect, turn: Turn) {
    paint_tinted(painter, tex, dest, uv, turn, egui::Color32::WHITE);
}

/// As `paint_turned`, multiplied by `tint` (a picture fading). Smaller than its pixels: filtered
/// on the graphics card at the size on the screen (`smooth_gpu`), or, until the picture is there,
/// from its halved copy of that size (`mipmap`).
pub fn paint_tinted(painter: &egui::Painter, tex: &Picture, dest: egui::Rect, uv: egui::Rect, turn: Turn, tint: egui::Color32) {
    let ppp = painter.ctx().pixels_per_point();
    let scale = dest.width() * ppp / (uv.width() * turned_size(tex, turn).x);
    let corners = [(dest.left_top(), uv.left_top()), (dest.right_top(), uv.right_top()), (dest.right_bottom(), uv.right_bottom()), (dest.left_bottom(), uv.left_bottom())];
    let corners = corners.map(|(pos, shown)| (pos, turn.source_uv(shown)));
    if crate::mipmap::smoothed(scale)
        && let Some((id, corners)) = filtered(tex, scale, ppp, dest, corners, turn)
    {
        quad(painter, id, corners, tint);
        return;
    }
    // The picture's pixels on whole pixels of the screen: half a pixel off, each screen pixel takes
    // the mean of two of the picture, and lines one pixel wide at 100% came out grey (P68, IronManL,
    // 17/11; at 167% too, where the view's edge falls inside a pixel).
    let shift = onto_pixels(dest.min, uv.min.to_vec2() * turned_size(tex, turn), scale, ppp);
    quad(painter, tex.id_at(scale), corners.map(|(pos, uv)| (pos + shift, uv)), tint);
}

/// How far (in points, less than half a pixel) to move a picture whose pixel `first` (in pixels of
/// the picture, maybe a fraction) is drawn at `at`, `scale` screen pixels per pixel, so that the
/// edges of its pixels fall on the edges of the screen's.
fn onto_pixels(at: egui::Pos2, first: egui::Vec2, scale: f32, ppp: f32) -> egui::Vec2 {
    // Where the picture's pixel 0 starts, in pixels of the screen.
    let zero = at.to_vec2() * ppp - first * scale;
    (zero.round() - zero) / ppp
}

/// The corners of `dest` on the pixels of the screen, with the points of the picture filtered
/// at that size: the texture and its corners.
fn filtered(tex: &Picture, scale: f32, ppp: f32, dest: egui::Rect, corners: [(egui::Pos2, egui::Pos2); 4], turn: Turn) -> Option<(egui::TextureId, [(egui::Pos2, egui::Pos2); 4])> {
    let snap = |p: egui::Pos2| (p.to_vec2() * ppp).round().to_pos2() / ppp;
    let dest = egui::Rect::from_min_max(snap(dest.min), snap(dest.max));
    let px = [(dest.width() * ppp).round() as u32, (dest.height() * ppp).round() as u32];
    let out = if turn.sideways() { [px[1], px[0]] } else { px };
    let part = egui::Rect::from_points(&corners.map(|(_, s)| s));
    let (id, extent) = crate::smooth_gpu::resampled(tex, scale, part, out)?;
    let shown = [dest.left_top(), dest.right_top(), dest.right_bottom(), dest.left_bottom()];
    let mut i = 0;
    Some((
        id,
        corners.map(|(_, s)| {
            let at = ((s - part.min) / part.size() * extent).to_pos2();
            i += 1;
            (shown[i - 1], at)
        }),
    ))
}

/// The whole texture `id` in `dest`, turned: a video's frame, which has no smaller copies.
pub fn paint_frame(painter: &egui::Painter, id: egui::TextureId, dest: egui::Rect, turn: Turn) {
    let corners = [(dest.left_top(), egui::pos2(0.0, 0.0)), (dest.right_top(), egui::pos2(1.0, 0.0)), (dest.right_bottom(), egui::pos2(1.0, 1.0)), (dest.left_bottom(), egui::pos2(0.0, 1.0))];
    quad(painter, id, corners.map(|(pos, shown)| (pos, turn.source_uv(shown))), egui::Color32::WHITE);
}

/// While set, the pictures are drawn squeezed by `by` towards the window's top left corner: the
/// viewer laid out for the whole monitor, shown in the window before it goes to full screen
/// (`viewer::ahead`).
pub fn set_squeeze(ctx: &egui::Context, by: Option<egui::Vec2>) {
    let id = egui::Id::unique("squeeze");
    ctx.data_mut(|d| match by {
        Some(by) => {
            d.insert_temp(id, by);
        }
        None => d.remove::<egui::Vec2>(id),
    });
}

/// `window` over `monitor`, side by side: what the monitor's picture is squeezed by to fill the window.
pub fn squeeze(window: egui::Vec2, monitor: egui::Vec2) -> egui::Vec2 {
    egui::vec2(window.x / monitor.x.max(1.0), window.y / monitor.y.max(1.0))
}

/// What the pictures are squeezed by now (`set_squeeze`): 1 but in the frames before full screen.
pub fn squeeze_now(ctx: &egui::Context) -> egui::Vec2 {
    ctx.data(|d| d.get_temp::<egui::Vec2>(egui::Id::unique("squeeze"))).unwrap_or(egui::Vec2::splat(1.0))
}

/// A picture on the four corners (position, point of the texture), clockwise from the top left.
fn quad(painter: &egui::Painter, id: egui::TextureId, corners: [(egui::Pos2, egui::Pos2); 4], tint: egui::Color32) {
    let by = squeeze_now(painter.ctx());
    let mut mesh = egui::Mesh::with_texture(id);
    for (pos, uv) in corners {
        mesh.vertices.push(egui::epaint::Vertex { pos: (pos.to_vec2() * by).to_pos2(), uv, color: tint });
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(mesh);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn its_pixels_onto_the_screen_pixels() {
        let zero = |at: egui::Pos2, first: egui::Vec2, scale: f32, ppp: f32| {
            let shift = onto_pixels(at, first, scale, ppp);
            assert!(shift.x.abs() * ppp <= 0.5 && shift.y.abs() * ppp <= 0.5);
            (at + shift).to_vec2() * ppp - first * scale
        };
        let whole = |v: egui::Vec2| (v - v.round()).length() < 1e-3;
        // The view's edge at 7.54 showing from pixel 228.46 (P68 on the Samsung, 100%).
        assert!(whole(zero(egui::pos2(7.54, 3.2), egui::vec2(228.46, 0.0), 1.0, 1.0)));
        // At 167%, the edge 4.5 points in and the picture from pixel 300.2, at 100% and 200%.
        assert!(whole(zero(egui::pos2(4.5, 60.3), egui::vec2(300.2, 10.7), 1.0, 5.0 / 3.0)));
        assert!(whole(zero(egui::pos2(4.5, 60.3), egui::vec2(300.2, 10.7), 2.0, 5.0 / 3.0)));
    }
}
