//! The objects of the editor on the screen (`canvas`): drawn by `edit::render` into a texture
//! of the screen's own size, again only when the document or the view changed. Moved from
//! `canvas.rs` on 2026-12-04 (R1).

use eframe::egui::{self, Rect, TextureId};

use super::canvas::View;
use super::{Drawn, Seen, Window};
use crate::edit::render;
use crate::rotate;

/// The objects, drawn by `edit::render` for this view at the screen's own
/// pixels; drawn again only when the document or the view changed.
pub(super) fn objects_texture(ui: &egui::Ui, w: &mut Window, view: &View, rect: Rect) -> Option<TextureId> {
    if w.doc.objects.is_empty() {
        return None;
    }
    let ppp = ui.ctx().pixels_per_point();
    // The letters being typed on the image are hidden: the field over them shows them. The
    // document copied only when it is drawn again.
    let seen = Seen { made: w.filters_made, at: view.at, k: view.k, rect, ppp };
    let drawn = &w.objects;
    let doc = super::typing::with_hidden(&mut w.doc, w.editing.filter(|_| w.font_preview.is_none()), |doc| match drawn {
        Some((d, _)) if d.seen == seen && d.doc == *doc => None,
        _ => Some(doc.clone()),
    });
    let Some(doc) = doc else { return w.objects.as_ref().map(|(_, t)| t.id()) };
    let key = Drawn { doc, seen };
    let (iw, ih) = w.size();
    let (left, top) = rotate::corner(iw, ih, w.doc.crop);
    let p0 = view.image(rect.min);
    let part = render::View { x: p0.x - left, y: p0.y - top, w: (rect.width() * ppp).round().max(1.0) as u32, h: (rect.height() * ppp).round().max(1.0) as u32, scale: view.k * ppp };
    let pixmap = render::render(&key.doc, w.upright(), &part, &crate::decode::usvg_options())?;
    let img = egui::ColorImage::from_rgba_premultiplied([pixmap.width() as usize, pixmap.height() as usize], pixmap.data());
    match &mut w.objects {
        Some((drawn, tex)) => {
            tex.set(img, egui::TextureOptions::LINEAR);
            *drawn = key;
        }
        None => w.objects = Some((key, ui.ctx().load_texture("edit-objects", img, egui::TextureOptions::LINEAR))),
    }
    w.objects.as_ref().map(|(_, t)| t.id())
}
