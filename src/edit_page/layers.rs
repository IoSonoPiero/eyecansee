//! The objects of the editor on the screen (`canvas`), in the layers of `edit::layers`: those
//! drawn by `edit::render` into textures of the screen's own size, again only when their part of
//! the document or the view changed; each pasted piece a picture of its own on the graphics card,
//! loaded once and moved, turned and resized there (R1, #369: a piece of 12 megapixels made every
//! frame of a drag take 250 ms). The texture of the objects moved from `canvas.rs` on 2026-12-04.

use eframe::egui::{self, Color32, ColorImage, Rect, TextureHandle, TextureOptions, Vec2, pos2};

use super::Window;
use super::canvas::View;
use crate::edit::doc::{Doc, Obj, Pixels, Shape};
use crate::edit::layers::{self, Layer};
use crate::edit::render;
use crate::mipmap::Picture;
use crate::rotate;

/// What a texture of objects was drawn for: its part of the document (the letters being typed
/// hidden) and the rest.
pub(super) struct Drawn {
    doc: Doc,
    pub(super) seen: Seen,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Seen {
    /// Previews of filters made since (`Window::filters_made`): not in the document's equality.
    made: u64,
    pub(super) at: Vec2,
    pub(super) k: f32,
    rect: Rect,
    ppp: f32,
}

/// The objects on the screen: the textures of the layers drawn by the processor, from the bottom
/// up, and the pictures of the pieces on the graphics card, each with its pixels (held: no other
/// piece takes their address meanwhile).
#[derive(Default)]
pub(super) struct Screen {
    pub(super) drawn: Vec<(Drawn, TextureHandle)>,
    pub(super) pieces: Vec<(Pixels, Picture)>,
}

/// The objects of `w` over the photo, in their order.
pub(super) fn paint(ui: &egui::Ui, painter: &egui::Painter, w: &mut Window, view: &View, rect: Rect) {
    let layers = drawn_layers(ui, w, view, rect);
    keep_pieces(ui.ctx(), w, &layers);
    let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    let mut drawn = w.objects.drawn.iter();
    for layer in &layers {
        match layer {
            Layer::Drawn(_) => {
                if let Some((_, tex)) = drawn.next() {
                    painter.image(tex.id(), rect, whole, Color32::WHITE);
                }
            }
            Layer::Piece(i) => piece(ui, painter, w, view, *i),
        }
    }
}

/// The places of the objects of each layer drawn by the processor.
fn places(layers: &[Layer]) -> impl Iterator<Item = &[usize]> {
    layers.iter().filter_map(|l| if let Layer::Drawn(p) = l { Some(p.as_slice()) } else { None })
}

/// The layers of `w`'s document, the textures of those drawn by the processor made again where
/// their part of the document or the view changed. The document copied only for a layer drawn
/// again (audit 5.13).
fn drawn_layers(ui: &egui::Ui, w: &mut Window, view: &View, rect: Rect) -> Vec<Layer> {
    if w.doc.objects.is_empty() {
        w.objects.drawn.clear();
        return Vec::new();
    }
    let ppp = ui.ctx().pixels_per_point();
    let seen = Seen { made: w.filters_made, at: view.at, k: view.k, rect, ppp };
    let drawn = &w.objects.drawn;
    // The letters being typed on the image are hidden: the field over them shows them.
    let (layers, again) = super::typing::with_hidden(&mut w.doc, w.editing.filter(|_| w.font_preview.is_none()), |doc| {
        let layers = layers::split(&doc.objects);
        let again: Vec<Option<Doc>> = places(&layers)
            .enumerate()
            .map(|(n, places)| match drawn.get(n) {
                Some((d, _)) if d.seen == seen && layers::same(&d.doc, doc, places) => None,
                _ => Some(layers::part(doc, places)),
            })
            .collect();
        (layers, again)
    });
    let count = again.len();
    if again.iter().any(Option::is_some) {
        let (iw, ih) = w.size();
        let (left, top) = rotate::corner(iw, ih, w.doc.crop);
        let p0 = view.image(rect.min);
        let part = render::View { x: p0.x - left, y: p0.y - top, w: (rect.width() * ppp).round().max(1.0) as u32, h: (rect.height() * ppp).round().max(1.0) as u32, scale: view.k * ppp };
        let options = crate::decode::usvg_options();
        for (n, doc) in again.into_iter().enumerate() {
            let Some(doc) = doc else { continue };
            // Nothing of it when it cannot be drawn (`render::tree` says why in the log).
            let img = render::render(&doc, w.upright(), &part, &options).map_or_else(|| ColorImage::filled([1, 1], Color32::TRANSPARENT), |p| ColorImage::from_rgba_premultiplied([p.width() as usize, p.height() as usize], p.data()));
            let key = Drawn { doc, seen };
            match w.objects.drawn.get_mut(n) {
                Some((d, tex)) => {
                    tex.set(img, TextureOptions::LINEAR);
                    *d = key;
                }
                None => w.objects.drawn.push((key, ui.ctx().load_texture("edit-objects", img, TextureOptions::LINEAR))),
            }
        }
    }
    w.objects.drawn.truncate(count);
    layers
}

/// The pictures of the pieces of `layers` on the graphics card: made the first time a piece's
/// pixels are shown, let go once no piece shown has them (those of Undo are not kept there).
fn keep_pieces(ctx: &egui::Context, w: &mut Window, layers: &[Layer]) {
    let (doc, screen) = (&w.doc, &mut w.objects);
    let shown: Vec<&Pixels> = layers
        .iter()
        .filter_map(|l| match l {
            Layer::Piece(i) => match doc.objects.get(*i).map(|o| &o.shape) {
                Some(Shape::Patch { pixels, .. }) => Some(pixels),
                _ => None,
            },
            Layer::Drawn(_) => None,
        })
        .collect();
    screen.pieces.retain(|(p, _)| shown.contains(&p));
    for p in shown {
        if !screen.pieces.iter().any(|(q, _)| q == p) {
            screen.pieces.push((p.clone(), picture(ctx, p)));
        }
    }
}

/// The picture of a piece's pixels for the graphics card, with its halved copies (`mipmap`);
/// smaller beyond the largest texture it takes, as the photo (`decode::preview`).
fn picture(ctx: &egui::Context, p: &Pixels) -> Picture {
    let img = p.image();
    let most = ctx.input(|i| i.max_texture_side).min(crate::decode::MAX_SIDE as usize) as u32;
    let colour = if img.width().max(img.height()) > most {
        let small = crate::reduce::fit(&image::DynamicImage::ImageRgba8(img.clone()), most);
        ColorImage::from_rgba_unmultiplied([small.width() as usize, small.height() as usize], small.as_raw())
    } else {
        ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw())
    };
    Picture::now(ctx, "edit-piece", colour, crate::mipmap::SMALLEST_PICTURE)
}

/// The piece at `i` drawn by the graphics card from its picture: its four corners where `render`
/// puts them (`layers::corners`), at its opacity; filtered at the size on the screen as the photo
/// (`canvas::shown_texture`).
fn piece(ui: &egui::Ui, painter: &egui::Painter, w: &Window, view: &View, i: usize) {
    let Some(Obj { shape: Shape::Patch { area, pixels, mirrored }, style }) = w.doc.objects.get(i) else { return };
    let Some((_, pic)) = w.objects.pieces.iter().find(|(p, _)| p == pixels) else { return };
    let [tw, th] = pic.resolution().map(|v| v as f32);
    let ppp = ui.ctx().pixels_per_point();
    let out = [area.w.abs() * view.k * ppp, area.h.abs() * view.k * ppp];
    let scale = (out[0] / tw).max(out[1] / th);
    let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    let size = out.map(|v| v.round().max(1.0) as u32);
    let filtered = crate::mipmap::smoothed(scale).then(|| crate::smooth_gpu::resampled(pic, scale, whole, size)).flatten();
    let (id, extent) = filtered.unwrap_or_else(|| (pic.id_at(scale), Vec2::splat(1.0)));
    let tint = tint(style.opacity);
    let mut mesh = egui::Mesh::with_texture(id);
    for (p, [u, v]) in layers::corners(area, *mirrored) {
        mesh.vertices.push(egui::epaint::Vertex { pos: view.of(p, w.doc.angle), uv: pos2(u * extent.x, v * extent.y), color: tint });
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(mesh);
}

/// What a piece's picture is multiplied by on the card: its opacity (`render` draws it in a group
/// of that opacity).
fn tint(opacity: f32) -> Color32 {
    Color32::from_white_alpha((opacity.clamp(0.0, 1.0) * 255.0).round() as u8)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::doc::{Area, Pt, Style};

    /// A piece as transparent on the card as the processor draws it: the picture's premultiplied
    /// colour times the tint is the pixel `render` makes, within one step.
    #[test]
    fn a_piece_is_as_transparent_as_the_processor_draws_it() {
        let pixels = Pixels::new(image::RgbaImage::from_pixel(10, 10, image::Rgba([200, 100, 50, 255])));
        for opacity in [1.0, 0.6, 0.25] {
            let area = Area { centre: Pt::new(0.0, 0.0), w: 20.0, h: 20.0, rot: 0.0 };
            let doc = Doc { objects: vec![Obj { shape: Shape::Patch { area, pixels: pixels.clone(), mirrored: false }, style: Style { opacity, ..Style::default() } }], ..Doc::new(40, 40, None) };
            let cpu = render::render(&doc, (40, 40), &render::View { x: 0.0, y: 0.0, w: 40, h: 40, scale: 1.0 }, &render::tests::options()).unwrap().pixel(20, 20).unwrap();
            let t = tint(opacity);
            let card = |c: u8, k: u8| (c as u32 * k as u32 + 127) / 255;
            let pairs = [(cpu.red(), card(200, t.r())), (cpu.green(), card(100, t.g())), (cpu.blue(), card(50, t.b())), (cpu.alpha(), card(255, t.a()))];
            for (c, g) in pairs {
                assert!((c as i32 - g as i32).abs() <= 1, "opacity {opacity}: the processor {c}, the card {g}");
            }
        }
    }
}
