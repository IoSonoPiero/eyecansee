//! The editor's canvas: the image turned by the GPU, the cover boxes, the texture of the other
//! objects, and over them the crop (Rotate and crop) or the selection; the mouse and the wheel on
//! them. Rotate and crop's part moved from `rotate_page.rs` on 2026-11-05.

use eframe::egui::{self, Color32, CursorIcon, Pos2, Rect, TextureId, Vec2};

use super::{GRAB, Hold, Tool, Window};
use crate::edit::doc::{Obj, Pt, Shape};
use crate::edit::geom::{self, Kind};
use crate::mipmap::Picture;
use crate::edit::turn;
use crate::input_hook::{at_release, drag_at, dragged_to};
use crate::rotate::{self, Crop};

/// From image pixels (rotated, from the centre of the image) to the screen and back.
pub(super) struct View {
    pub(super) centre: Pos2,
    pub(super) at: Vec2,
    pub(super) k: f32,
}

impl View {
    pub(super) fn screen(&self, p: Vec2) -> Pos2 {
        self.centre + (p - self.at) * self.k
    }

    pub(super) fn image(&self, s: Pos2) -> Vec2 {
        (s - self.centre) / self.k + self.at
    }

    pub(super) fn crop(&self, c: Crop) -> Rect {
        Rect::from_center_size(self.screen(egui::vec2(c.cx, c.cy)), egui::vec2(c.w, c.h) * self.k)
    }

    /// A point of the document (before the free angle) on the screen, and back.
    pub(super) fn of(&self, p: Pt, angle: f32) -> Pos2 {
        let q = geom::turned(p, angle);
        self.screen(egui::vec2(q.x, q.y))
    }

    pub(super) fn doc(&self, s: Pos2, angle: f32) -> Pt {
        let v = self.image(s);
        geom::turned(Pt::new(v.x, v.y), -angle)
    }
}

/// The image, the objects and the crop or the selection, and the mouse on them.
pub(super) fn canvas(ui: &mut egui::Ui, w: &mut Window, tex: &Picture, size: Vec2) {
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click_and_drag());
    // For a screen reader, as in the viewer (`App::name_shown`): Tab reaches it.
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, crate::source::name(&w.path)));
    let (iw, ih) = w.size();
    let crop_tool = w.tool == Tool::Crop;
    let (at, k) = w.view.unwrap_or_else(|| {
        let c = w.doc.crop;
        if crop_tool {
            // Everything in view: the rotated image and the crop, if it goes further.
            let (bw, bh) = rotate::bounds(iw, ih, w.doc.angle);
            let (vw, vh) = (bw.max(2.0 * c.cx.abs() + c.w), bh.max(2.0 * c.cy.abs() + c.h));
            (Vec2::ZERO, (rect.width() / vw).min(rect.height() / vh) * 0.92)
        } else {
            // The result: what is inside the crop.
            (egui::vec2(c.cx, c.cy), (rect.width() / c.w).min(rect.height() / c.h) * 0.95)
        }
    });
    let view = View { centre: rect.center(), at, k };
    if crop_tool {
        super::crop_canvas::mouse(ui, w, &response, &view, rect);
    } else if w.tool == Tool::Marquee {
        marquee_mouse(ui, w, &response, &view, rect);
    } else {
        objects_mouse(ui, w, &response, &view, rect);
    }
    // Drawn with the view after the mouse moved it.
    let (at, k) = w.view.unwrap_or((at, k));
    w.shown = (at, k);
    // A text or bubble that takes the keys is typed on the image.
    if w.focus_text && let Some(i) = w.selected.filter(|&i| super::typing::can(&w.doc, i)) {
        w.editing = Some(i);
        // A typing that starts has no pause of the one before (`typing::paused`).
        w.typing_paused = false;
    }
    let view = View { centre: rect.center(), at, k };
    paint(ui, w, tex, &view, rect);
    // While the list of fonts is open the letters drawn show the font pointed at, and the field
    // waits for the list to close, which took its keys: every font pointed at would be given to
    // egui (#310).
    // Paused only while there is a text being typed (`typing::paused`).
    w.typing_paused = w.editing.is_some() && (w.typing_paused || w.font_preview.is_some());
    if let Some(i) = w.editing.filter(|_| !crop_tool && w.font_preview.is_none()) {
        let centre = match &w.doc.objects.get(i).map(|o| &o.shape) {
            Some(Shape::Text { at, .. }) => *at,
            Some(Shape::Bubble { area, .. }) => area.centre,
            _ => crate::edit::doc::Pt::default(),
        };
        let angle = w.doc.angle;
        // The image itself pressed or clicked in this frame, not a list or a window over it.
        let pressed = response.clicked() || response.drag_stopped() || (response.is_pointer_button_down_on() && ui.input(|i| i.pointer.any_pressed()));
        super::typing::overlay(ui, w, i, (view.of(centre, angle), pressed), k);
    }
}

/// The photo's texture as shown and the part of it that holds the photo (0 to 1). Smaller than
/// its pixels: filtered on the graphics card at the size on the screen (`smooth_gpu`), or, until
/// the photo is there, its halved copy of that size (`mipmap`). `k` counts the image's pixels,
/// the texture has fewer beyond 8192.
fn shown_texture(ui: &egui::Ui, w: &Window, tex: &Picture, view: &View, (iw, ih): (f32, f32)) -> (TextureId, Vec2) {
    let turned = crate::paint::turned_size(tex, w.doc.turn);
    let scale = view.k * ui.ctx().pixels_per_point() * iw.max(ih) / turned.x.max(turned.y);
    let out = tex.resolution().map(|v| (v as f32 * scale).round() as u32);
    let whole = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
    match crate::mipmap::smoothed(scale).then(|| crate::smooth_gpu::resampled(tex, scale, whole, out)).flatten() {
        Some(filtered) => filtered,
        None => (tex.id_at(scale), Vec2::splat(1.0)),
    }
}

fn paint(ui: &egui::Ui, w: &mut Window, tex: &Picture, view: &View, rect: Rect) {
    let painter = ui.painter_at(rect);
    let stage = crate::theme::stage(ui.visuals());
    painter.rect_filled(rect, 0.0, stage);
    let cr = view.crop(w.doc.crop);
    if w.transparent {
        checker(&painter, cr.intersect(rect));
    } else {
        painter.rect_filled(cr, 0.0, w.color);
    }
    // The four corners of the image, rotated clockwise around its centre; the GPU does the rest.
    let (iw, ih) = w.size();
    let (s, c) = (w.doc.angle as f64).to_radians().sin_cos();
    let (s, c) = (s as f32, c as f32);
    let (id, extent) = shown_texture(ui, w, tex, view, (iw, ih));
    let mut mesh = egui::Mesh::with_texture(id);
    for (x, y) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
        let (qx, qy) = ((x - 0.5) * iw, (y - 0.5) * ih);
        let pos = view.screen(egui::vec2(qx * c - qy * s, qx * s + qy * c));
        let uv = (w.doc.turn.source_uv(egui::pos2(x, y)).to_vec2() * extent).to_pos2();
        mesh.vertices.push(egui::epaint::Vertex { pos, uv, color: Color32::WHITE });
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(mesh);
    // Every object in its order, the cover boxes among them (`edit::render`), the pasted pieces
    // on the graphics card (`layers`).
    super::layers::paint(ui, &painter, w, view, rect);
    if w.tool == Tool::Crop {
        super::crop_canvas::crop_overlay(&painter, w, rect, cr);
    } else {
        // Only the result is seen: outside the crop the background.
        for r in outside(rect, cr) {
            painter.rect_filled(r, 0.0, stage);
        }
        if let Some(o) = w.selected.and_then(|i| w.doc.objects.get(i)) {
            selection(&painter, o, view, w.doc.angle);
        }
        if let Some((_, at, top)) = turn_handle(w, view) {
            knob(&painter, top, at);
        }
        if let Some(a) = w.marquee {
            ants(&painter, a, view, w.doc.angle);
        }
        // A highlighter or a spotlight being drawn shows its box: on a dark photo the tint alone
        // hardly shows where it goes.
        if let Some(Hold::Draw { index: Some(i), .. }) = &w.hold
            && let Some(o) = w.doc.objects.get(*i)
            && matches!(o.shape, Shape::Highlight { .. } | Shape::Spotlight(_))
            && let Some(a) = o.shape.area()
        {
            ants(&painter, *a, view, w.doc.angle);
        }
    }
}

/// The four bands of `rect` around `cr`.
pub(super) fn outside(rect: Rect, cr: Rect) -> [Rect; 4] {
    [
        Rect::from_min_max(rect.min, egui::pos2(rect.max.x, cr.min.y)),
        Rect::from_min_max(egui::pos2(rect.min.x, cr.max.y), rect.max),
        Rect::from_min_max(egui::pos2(rect.min.x, cr.min.y), egui::pos2(cr.min.x, cr.max.y)),
        Rect::from_min_max(egui::pos2(cr.max.x, cr.min.y), egui::pos2(rect.max.x, cr.max.y)),
    ]
}

pub(super) fn handle(painter: &egui::Painter, p: Pos2) {
    let r = Rect::from_center_size(p, egui::vec2(9.0, 9.0));
    painter.rect_filled(r, 1.0, Color32::WHITE);
    painter.rect_stroke(r, 1.0, egui::Stroke::new(1.0, Color32::from_gray(40)), egui::StrokeKind::Outside);
}

/// The round handle that turns an object or the image, at `at` on a stem from `foot`.
pub(super) fn knob(painter: &egui::Painter, foot: Pos2, at: Pos2) {
    painter.line_segment([foot, at], egui::Stroke::new(1.5, Color32::from_rgb(0x4F, 0xC3, 0xF7)));
    painter.circle(at, 5.5, Color32::WHITE, egui::Stroke::new(1.0, Color32::from_gray(40)));
}

/// The selected object outlined, with its handles.
fn selection(painter: &egui::Painter, o: &Obj, view: &View, angle: f32) {
    let outline: Vec<Pos2> = match &o.shape {
        Shape::Line(a, b, c) | Shape::Arrow(a, b, c) => geom::curve(*a, *b, *c).into_iter().map(|p| view.of(p, angle)).collect(),
        Shape::Text { path: Some((a, b, c)), .. } => geom::curve(*a, *b, *c).into_iter().map(|p| view.of(p, angle)).collect(),
        Shape::Bubble { area, .. } => geom::handles(&Obj { shape: Shape::Rect(*area), style: o.style }).into_iter().map(|p| view.of(p, angle)).collect(),
        Shape::Text { at, text, size, rot, font, .. } => {
            let area = geom::text_area(*at, text, *size, *rot, font.as_deref());
            let box_ = crate::edit::doc::Obj { shape: Shape::Rect(area), style: o.style };
            geom::handles(&box_).into_iter().map(|p| view.of(p, angle)).collect()
        }
        _ => geom::handles(o).into_iter().map(|p| view.of(p, angle)).collect(),
    };
    let closed = outline.len() > 2;
    for stroke in [egui::Stroke::new(3.0, Color32::from_black_alpha(160)), egui::Stroke::new(1.5, Color32::from_rgb(0x4F, 0xC3, 0xF7))] {
        if closed {
            painter.add(egui::Shape::closed_line(outline.clone(), stroke));
        } else {
            painter.add(egui::Shape::line(outline.clone(), stroke));
        }
    }
    for p in geom::handles(o) {
        handle(painter, view.of(p, angle));
    }
}

/// Grey squares where the result will be transparent.
fn checker(painter: &egui::Painter, area: Rect) {
    const SQ: f32 = 10.0;
    painter.rect_filled(area, 0.0, Color32::from_gray(190));
    let mut y = area.min.y;
    while y < area.max.y {
        let mut x = area.min.x + if ((y - area.min.y) / SQ) as i32 % 2 == 0 { 0.0 } else { SQ };
        while x < area.max.x {
            painter.rect_filled(Rect::from_min_max(egui::pos2(x, y), egui::pos2((x + SQ).min(area.max.x), (y + SQ).min(area.max.y))), 0.0, Color32::from_gray(140));
            x += 2.0 * SQ;
        }
        y += SQ;
    }
}

/// The other tools: Select picks, moves and resizes objects, the drawing tools draw them, a text
/// is placed with a click; the right or middle button moves the view.
fn objects_mouse(ui: &egui::Ui, w: &mut Window, response: &egui::Response, view: &View, rect: Rect) {
    // Alt with a drawing tool: the eyedropper for a click, the tool stays (as in Photoshop). Not
    // with one without colours (the Spotlight), whose bar has no eyedropper (#344).
    if w.picking.is_some() || (matches!(w.tool, Tool::Draw(kind) if super::style_bar::coloured(kind)) && ui.input(at_release).alt) {
        return super::pick::mouse(ui, w, response, view);
    }
    let angle = w.doc.angle;
    // Within reach of the pointer, in image pixels.
    let tol = GRAB / view.k;
    if let Some(s) = response.hover_pos() {
        ui.ctx().set_cursor_icon(hover_cursor(w, view, s, tol));
    }
    if response.double_clicked() {
        double_clicked(w, dragged_to(ui, response).map(|s| view.doc(s, angle)), tol);
    }
    let pan = response.dragged_by(egui::PointerButton::Secondary) || response.dragged_by(egui::PointerButton::Middle);
    if response.drag_started()
        && let Some(s) = ui.input(|i| i.pointer.press_origin()).or(response.interact_pointer_pos())
    {
        drag_started(w, view, s, pan, tol);
    }
    if let (Some(mut hold), Some((s, held))) = (w.hold.take(), drag_at(ui, response)) {
        let p = view.doc(s, angle);
        let square = held.shift;
        match &mut hold {
            // From the object as the drag started, with the preview made since (the one it started
            // with showed the part it came from).
            Hold::Move { index, start, from } => w.doc.objects[*index] = geom::redrawn(&mut w.doc.objects[*index], geom::moved(start, Pt::new(p.x - from.x, p.y - from.y))),
            // Shift keeps the proportions the box had; a pasted piece keeps them (with "Keep the
            // proportions" on, as it starts) and Shift frees them, as pixel layers in photo editors.
            Hold::Handle { index, handle, start } => {
                let keep = if matches!(start.shape, Shape::Patch { .. }) { w.keep_patch != square } else { square };
                w.doc.objects[*index] = geom::redrawn(&mut w.doc.objects[*index], geom::with_handle_kept(start, *handle, p, keep));
            }
            // Shift: by 15° on the screen.
            Hold::Turn { index, start, rot } => {
                let turned;
                (turned, *rot) = turned_object(start, p, angle, square);
                w.doc.objects[*index] = geom::redrawn(&mut w.doc.objects[*index], turned);
            }
            Hold::Pan { at, k, from } => w.view = Some((*at - (s - *from) / *k, *k)),
            Hold::Marquee { .. } => {}
            Hold::Draw { kind: Kind::Pen, from, index } => by_hand(ui, w, view, *from, index, s),
            Hold::Draw { kind, from, index } => match (geom::drawn(*kind, *from, p, angle, w.style(*kind), square), *index) {
                (Some(o), Some(i)) => w.doc.objects[i] = geom::redrawn(&mut w.doc.objects[i], o),
                (Some(o), None) => {
                    w.doc.objects.push(o);
                    *index = Some(w.doc.objects.len() - 1);
                }
                (None, Some(i)) => {
                    w.doc.objects.remove(i);
                    *index = None;
                }
                (None, None) => {}
            },
        }
        w.hold = Some(hold);
    }
    if response.drag_stopped() {
        draw_ended(w);
    }
    if response.clicked()
        && let Some(s) = dragged_to(ui, response)
        && turn_at(w, view, s).is_none()
    {
        clicked(w, view.doc(s, angle), tol);
    }
    if response.hovered() {
        wheel(ui, w, view, rect, false);
    }
}

/// A line by hand from `from`, the object `index` once it has two points: a point more everywhere the
/// pointer went in this pass, not only where it is (`s`), one every point and a half of the screen.
fn by_hand(ui: &egui::Ui, w: &mut Window, view: &View, from: Pt, index: &mut Option<usize>, s: Pos2) {
    let mut path = ui.input(crate::input_hook::drag_path);
    if path.is_empty() {
        path.push(s);
    }
    for s in path {
        let p = view.doc(s, w.doc.angle);
        if let Some(i) = *index {
            geom::pen_to(&mut w.doc.objects[i], p, 1.5 / view.k);
        } else if let Some(o) = geom::drawn(Kind::Pen, from, p, w.doc.angle, w.style(Kind::Pen), false) {
            w.doc.objects.push(o);
            *index = Some(w.doc.objects.len() - 1);
        }
    }
}

/// The pointer's look at `s` on the screen with the other tools (`tol`: within reach, in image
/// pixels).
fn hover_cursor(w: &Window, view: &View, s: Pos2, tol: f32) -> CursorIcon {
    let p = view.doc(s, w.doc.angle);
    let on_handle = handle_at(w, view, s);
    match (&w.hold, w.tool) {
        (Some(Hold::Pan { .. } | Hold::Turn { .. }), _) => CursorIcon::Grabbing,
        (None, _) if turn_at(w, view, s).is_some() => CursorIcon::Grab,
        (Some(Hold::Move { .. }), _) => CursorIcon::Move,
        (Some(Hold::Handle { index, handle, .. }), _) => resize_cursor(w, view, *index, *handle),
        (Some(_), _) => CursorIcon::Crosshair,
        // A corner or an end of the selected object, with any tool: it resizes.
        (None, _) if let Some((i, h)) = on_handle => resize_cursor(w, view, i, h),
        (None, Tool::Draw(Kind::Text)) => CursorIcon::Text,
        (None, Tool::Draw(_)) => CursorIcon::Crosshair,
        (None, _) if geom::under(&w.doc.objects, p, tol).is_some() => CursorIcon::Move,
        (None, _) => CursorIcon::Default,
    }
}

/// A drag started at `s` on the screen with the left button (`pan`: with the right or middle
/// one): what it holds, `Window::hold`.
fn drag_started(w: &mut Window, view: &View, s: Pos2, pan: bool, tol: f32) {
    let angle = w.doc.angle;
    let p = view.doc(s, angle);
    let on_handle = handle_at(w, view, s);
    w.hold = Some(match w.tool {
        _ if pan => Hold::Pan { at: view.at, k: view.k, from: s },
        // The round handle above the selected object turns it, with any tool.
        _ if let Some(index) = turn_at(w, view, s) => {
            let start = w.doc.objects[index].clone();
            Hold::Turn { index, rot: turn::turn_box(&start.shape).map_or(0.0, |b| b.rot), start }
        }
        // Resizing the selected object needs no change of tool.
        Tool::Draw(_) if let Some((index, handle)) = on_handle => Hold::Handle { index, handle, start: w.doc.objects[index].clone() },
        // Placed with a click: a drag moves the view.
        Tool::Draw(Kind::Text | Kind::Step | Kind::Stamp) => Hold::Pan { at: view.at, k: view.k, from: s },
        Tool::Draw(kind) => Hold::Draw { kind, from: p, index: None },
        _ => picked(w, view, s, p, tol),
    });
    // A text or bubble being typed is let go of when turned: the field over it stays upright,
    // the letters under it turn (seen on 2026-11-15).
    if matches!(w.hold, Some(Hold::Turn { .. })) {
        w.editing = None;
        w.focus_text = false;
    }
}

/// The end of a drag: what a drawing tool drew is selected, but where nothing of it is in the
/// result (the saved file) it goes, with no step in the history (a rectangle
/// drawn on the dark area around the image).
fn draw_ended(w: &mut Window) {
    if let Some(Hold::Draw { kind, index: Some(i), .. }) = w.hold.take() {
        if geom::outside(&w.doc.objects[i], w.doc.angle, w.doc.crop) {
            w.doc.objects.remove(i);
            w.selected = None;
            w.focus_text = false;
            return;
        }
        w.selected = Some(i);
        // A bubble just drawn takes the keys, for its text.
        w.focus_text = kind == Kind::Bubble;
    }
}

/// A double click on a text or a bubble: its letters to change, in the bar's field; elsewhere
/// everything in view (but with Text, whose clicks place texts).
fn double_clicked(w: &mut Window, p: Option<Pt>, tol: f32) {
    // With Select, or with Text and Speech bubble on their own objects.
    let under = |p| match w.tool {
        Tool::Draw(kind) => geom::under_of(&w.doc.objects, p, tol, kind),
        _ => geom::under(&w.doc.objects, p, tol),
    };
    let text = p.and_then(under).filter(|&i| matches!(Kind::of(&w.doc.objects[i]), Kind::Text | Kind::Bubble));
    match text {
        Some(i) => {
            w.selected = Some(i);
            w.focus_text = true;
        }
        None if w.tool != Tool::Draw(Kind::Text) => w.view = None,
        None => {}
    }
}

/// A drag started with Select (or a drawing tool on nothing to draw): a handle of the selected
/// object, an object, or the view.
fn picked(w: &mut Window, view: &View, s: Pos2, p: Pt, tol: f32) -> Hold {
    if let Some((i, h)) = handle_at(w, view, s) {
        return Hold::Handle { index: i, handle: h, start: w.doc.objects[i].clone() };
    }
    match geom::under(&w.doc.objects, p, tol) {
        Some(i) => {
            w.selected = Some(i);
            Hold::Move { index: i, start: w.doc.objects[i].clone(), from: p }
        }
        None => {
            w.selected = None;
            Hold::Pan { at: view.at, k: view.k, from: s }
        }
    }
}

/// The selection's outline: black dashes on white, seen on any photo.
fn ants(painter: &egui::Painter, a: crate::edit::doc::Area, view: &View, angle: f32) {
    let o = Obj { shape: Shape::Rect(a), style: crate::edit::doc::Style::default() };
    let mut points: Vec<Pos2> = geom::handles(&o).into_iter().map(|p| view.of(p, angle)).collect();
    points.push(points[0]);
    painter.add(egui::Shape::line(points.clone(), egui::Stroke::new(1.5, Color32::WHITE)));
    painter.extend(egui::Shape::dashed_line(&points, egui::Stroke::new(1.5, Color32::BLACK), 6.0, 4.0));
}

/// Selection: a drag chooses a part of the image (upright on the screen), a click lets it go;
/// the right or middle button moves the view.
fn marquee_mouse(ui: &egui::Ui, w: &mut Window, response: &egui::Response, view: &View, rect: Rect) {
    if response.hovered() {
        ui.ctx().set_cursor_icon(if matches!(w.hold, Some(Hold::Pan { .. })) { CursorIcon::Grabbing } else { CursorIcon::Crosshair });
    }
    let pan = response.dragged_by(egui::PointerButton::Secondary) || response.dragged_by(egui::PointerButton::Middle);
    if response.drag_started()
        && let Some(s) = ui.input(|i| i.pointer.press_origin()).or(response.interact_pointer_pos())
    {
        w.hold = Some(if pan { Hold::Pan { at: view.at, k: view.k, from: s } } else { Hold::Marquee { from: view.doc(s, w.doc.angle), before: w.marquee } });
    }
    if let Some((s, held)) = drag_at(ui, response) {
        match &w.hold {
            Some(Hold::Marquee { from, .. }) => {
                let square = held.shift;
                let drawn = geom::drawn(Kind::Rect, *from, view.doc(s, w.doc.angle), w.doc.angle, crate::edit::doc::Style::default(), square);
                // On whole pixels, as Copy takes it.
                let size = if let Some(Ok((o, ..))) = &w.original { Some((o.image.width(), o.image.height())) } else { None };
                let a = drawn.and_then(|o| if let Shape::Rect(a) = o.shape { Some(a) } else { None });
                w.marquee = a.map(|a| size.map_or(a, |s| w.doc.on_pixels(a, s)));
            }
            Some(Hold::Pan { at, k, from }) => w.view = Some((*at - (s - *from) / *k, *k)),
            _ => {}
        }
    }
    if response.drag_stopped() {
        w.hold = None;
    }
    if response.clicked() {
        w.marquee = None;
    }
    if response.hovered() {
        wheel(ui, w, view, rect, false);
    }
}

/// The selected object that turns (`edit::turn::turn_box`), its turn handle on the screen and the
/// middle of its box's top side. While it is turned the handle goes round with the box it started
/// from, under the pointer: a stroke's box, made again upright from its points, left it behind.
fn turn_handle(w: &Window, view: &View) -> Option<(usize, Pos2, Pos2)> {
    let i = w.selected?;
    let mut area = turn::turn_box(&w.doc.objects.get(i)?.shape)?;
    if let Some(Hold::Turn { index, start, rot }) = &w.hold
        && *index == i
        && let Some(b) = turn::turn_box(&start.shape)
    {
        area = crate::edit::doc::Area { rot: *rot, ..b };
    }
    let at = |reach| view.of(turn::turn_handle(&area, reach), w.doc.angle);
    Some((i, at(super::patch::REACH / view.k), at(0.0)))
}

/// The selected object when its turn handle is within reach of `s`.
fn turn_at(w: &Window, view: &View, s: Pos2) -> Option<usize> {
    turn_handle(w, view).filter(|(_, at, _)| at.distance(s) <= GRAB).map(|(i, ..)| i)
}

/// The object as the turn started, its handle dragged to `p` (`edit::turn::turned_to`), and the
/// angle of its turn box. A stroke by hand has no angle of its own: it turns by as much as the
/// handle went round, by 15° from where it was with Shift; the others by 15° on the screen.
fn turned_object(start: &Obj, p: Pt, angle: f32, snap: bool) -> (Obj, f32) {
    let mut o = start.clone();
    let Some(a) = turn::turn_box(&o.shape) else { return (o, 0.0) };
    let on_screen = if matches!(o.shape, Shape::Pen(_)) { 0.0 } else { angle };
    let rot = turn::turned_to(&a, p, on_screen, snap);
    turn::set_rot(&mut o.shape, rot);
    (o, rot)
}

/// The selected object and its corner or end within reach of `s`, if any.
fn handle_at(w: &Window, view: &View, s: Pos2) -> Option<(usize, usize)> {
    let i = w.selected?;
    let h = geom::handles(w.doc.objects.get(i)?).iter().position(|h| view.of(*h, w.doc.angle).distance(s) <= GRAB)?;
    Some((i, h))
}

/// The resize pointer for a corner or end, slanted as it lies from the middle of the object.
fn resize_cursor(w: &Window, view: &View, index: usize, handle: usize) -> CursorIcon {
    let Some(o) = w.doc.objects.get(index) else { return CursorIcon::Crosshair };
    let points: Vec<Pos2> = geom::handles(o).into_iter().map(|p| view.of(p, w.doc.angle)).collect();
    let Some(&at) = points.get(handle) else { return CursorIcon::Crosshair };
    let centre = points.iter().fold(Vec2::ZERO, |a, p| a + p.to_vec2()) / points.len() as f32;
    let d = at.to_vec2() - centre;
    match () {
        _ if d.x.abs() < d.y.abs() * 0.4 => CursorIcon::ResizeVertical,
        _ if d.y.abs() < d.x.abs() * 0.4 => CursorIcon::ResizeHorizontal,
        _ if d.x * d.y > 0.0 => CursorIcon::ResizeNwSe,
        _ => CursorIcon::ResizeNeSw,
    }
}

/// A click: the Text tool places a text (or picks one to change), the others pick what is under it.
fn clicked(w: &mut Window, p: Pt, tol: f32) {
    // The text being typed is done: left empty, it goes (also when another one is placed now).
    w.drop_empty_texts();
    // With a drawing tool a click selects only an object of its own kind (its style in the bar);
    // anywhere else it places what the tool places (a text, a step, a stamp). Picking any object,
    // of any kind, is Select's (the second step, clicked where a line drawn
    // by hand passed, selected the line; it chose any object's tool before).
    let under = match w.tool {
        Tool::Draw(kind) => geom::under_of(&w.doc.objects, p, tol, kind),
        _ => geom::under(&w.doc.objects, p, tol),
    };
    if let (Some(i), Tool::Draw(kind)) = (under, w.tool) {
        w.selected = Some(i);
        w.focus_text = matches!(kind, Kind::Text | Kind::Bubble);
        return;
    }
    // Outside the result a text, a step or a stamp would not be in the saved file, and an empty
    // text there took the keys (issue #103): the click only lets the selection go.
    let placing = matches!(w.tool, Tool::Draw(Kind::Text | Kind::Step | Kind::Stamp));
    let q = geom::turned(p, w.doc.angle);
    if placing && !w.doc.crop.contains(q.x, q.y) {
        w.selected = None;
        w.focus_text = false;
        return;
    }
    if w.tool == Tool::Draw(Kind::Text) {
        if let Some(mut o) = geom::drawn(Kind::Text, p, p, w.doc.angle, w.style(Kind::Text), false) {
            // In the font chosen last.
            if let Shape::Text { font, .. } = &mut o.shape {
                font.clone_from(&w.text_font);
            }
            w.doc.objects.push(o);
            w.selected = Some(w.doc.objects.len() - 1);
        }
        w.focus_text = true;
    } else if w.tool == Tool::Draw(Kind::Step) {
        w.doc.objects.push(geom::step(p, w.doc.next_step(), w.doc.angle, w.style(Kind::Step)));
        w.selected = Some(w.doc.objects.len() - 1);
    } else if w.tool == Tool::Draw(Kind::Stamp) {
        w.doc.objects.push(geom::stamp(p, w.doc.angle, w.style(Kind::Stamp)));
        w.selected = Some(w.doc.objects.len() - 1);
    } else {
        w.selected = under;
    }
}

/// Shift + wheel turns by 0.1° a notch (with `turn`, in Rotate and crop); the wheel (or Ctrl +
/// wheel, or the pinch) zooms around the pointer.
pub(super) fn wheel(ui: &egui::Ui, w: &mut Window, view: &View, rect: Rect, turn: bool) {
    let (turns, notches, zoom, shift, pointer) = ui.input(|i| {
        let (mut turns, mut notches) = (0.0, 0.0);
        for e in &i.events {
            // Each by what was held at it: at the end of a slow frame it may be up already.
            if let egui::Event::MouseWheel { delta, modifiers, .. } = e {
                // Notches, not distance: one notch is 0.1°. Shift turns the wheel sideways on some systems.
                let n = (delta.y + delta.x).signum();
                match modifiers {
                    m if m.shift && turn => turns += n,
                    // Ctrl + wheel already comes as `zoom`.
                    m if m.command => {}
                    _ => notches += n,
                }
            }
        }
        (turns, notches, i.zoom_delta(), i.modifiers.shift, i.pointer.hover_pos())
    });
    if turns != 0.0 {
        w.set_angle(((w.doc.angle - turns * 0.1) * 10.0).round() / 10.0);
    }
    if turn && (shift || turns != 0.0) && notches == 0.0 {
        return;
    }
    let factor = zoom * 1.15f32.powf(notches);
    if factor != 1.0
        && let Some(p) = pointer
    {
        // The point under the pointer stays under it.
        let fixed = view.image(p);
        let k = (view.k * factor).clamp(super::ZOOM_LEAST, super::ZOOM_MOST);
        w.view = Some((fixed - (p - rect.center()) / k, k));
    }
}

#[cfg(test)]
mod tests {
    use super::*;


    /// A stroke by hand turned by its handle: by as much as the handle went round the middle of
    /// its box, by 15° from where it was with Shift, also on an image straightened by a free
    /// angle; the handle drawn under the pointer meanwhile, though the box made again from the
    /// points is upright. A step turns to 15° on the screen.
    #[test]
    fn strokes_turn_from_where_they_were() {
        use crate::edit::doc::{Area, Doc, Style};
        let pen = Obj { shape: Shape::Pen(vec![Pt::new(-10.0, 0.0), Pt::new(10.0, 0.0), Pt::new(10.0, 6.0)]), style: Style::default() };
        let centre = Pt::new(0.0, 3.0);
        let at = |deg: f32| {
            let d = geom::turned(Pt::new(0.0, -40.0), deg);
            Pt::new(centre.x + d.x, centre.y + d.y)
        };
        let (turned, rot) = turned_object(&pen, at(20.0), 10.0, true);
        assert_eq!(rot, 15.0, "by 15° from where it was, whatever the image's angle");
        let Shape::Pen(points) = &turned.shape else { unreachable!() };
        let first = geom::turned(Pt::new(-10.0, -3.0), 15.0);
        assert!((points[0].x - first.x).abs() < 1e-3 && (points[0].y - centre.y - first.y).abs() < 1e-3, "{points:?}");
        let (_, rot) = turned_object(&pen, at(20.0), 10.0, false);
        assert!((rot - 20.0).abs() < 1e-3);
        // The handle drawn from the box the turn started from, turned as far.
        let mut w = Window::new("p/a.png".into(), Default::default(), Tool::Select);
        w.doc = Doc::new(64, 48, None);
        w.doc.objects.push(turned);
        w.selected = Some(0);
        w.hold = Some(Hold::Turn { index: 0, start: pen, rot: 15.0 });
        let view = View { centre: egui::pos2(0.0, 0.0), at: Vec2::ZERO, k: 1.0 };
        let (_, knob, _) = turn_handle(&w, &view).unwrap();
        let d = geom::turned(Pt::new(0.0, -(3.0 + super::super::patch::REACH)), 15.0);
        let want = view.of(Pt::new(centre.x + d.x, centre.y + d.y), 0.0);
        assert!(knob.distance(want) < 1e-2, "{knob:?} {want:?}");
        // A step, placed upright on an image turned by 10°: pointed at 17° on the screen with
        // Shift, it shows at 15°, its own angle 5°.
        let step = geom::step(Pt::new(0.0, 0.0), 1, 10.0, Style::default());
        let (turned, rot) = turned_object(&step, geom::turned(Pt::new(0.0, -30.0), 7.0), 10.0, true);
        assert!((rot - 5.0).abs() < 1e-3 && turned.shape.area().map(|a: &Area| a.rot) == Some(rot), "{rot}");
    }

    /// Issue #103: a click outside the result with Text, Step numbers or Stamps places nothing and
    /// gives no text the keys; inside it places one. An empty text goes when another is placed.
    #[test]
    fn click_outside_places_nothing() {
        use crate::edit::doc::Doc;
        for kind in [Kind::Text, Kind::Step, Kind::Stamp] {
            let mut w = Window::new("p/a.png".into(), Default::default(), Tool::Draw(kind));
            w.doc = Doc::new(64, 48, None);
            clicked(&mut w, Pt::new(40.0, 0.0), 1.0);
            assert!(w.doc.objects.is_empty() && w.selected.is_none() && !w.focus_text, "{kind:?} outside");
            clicked(&mut w, Pt::new(-20.0, 10.0), 1.0);
            assert_eq!((w.doc.objects.len(), w.selected, w.focus_text), (1, Some(0), kind == Kind::Text), "{kind:?} inside");
        }
        let mut w = Window::new("p/a.png".into(), Default::default(), Tool::Draw(Kind::Text));
        w.doc = Doc::new(64, 48, None);
        clicked(&mut w, Pt::new(-20.0, 10.0), 1.0);
        // Turned by 90°, the result is 48 wide: y = 28 of the image, turned to the side, is
        // outside it (and x = 28 inside).
        w.doc.angle = 90.0;
        w.doc.crop = crate::rotate::Crop::centred(48.0, 64.0);
        clicked(&mut w, Pt::new(0.0, 28.0), 1.0);
        assert!(w.doc.objects.is_empty() && w.selected.is_none(), "the empty text went, none placed");
        clicked(&mut w, Pt::new(28.0, 0.0), 1.0);
        clicked(&mut w, Pt::new(-20.0, 0.0), 1.0);
        assert_eq!((w.doc.objects.len(), w.selected), (1, Some(0)), "the first, empty, went");
    }

    /// A drag with a drawing tool all on the dark area around the result draws nothing: the
    /// document is as before (no step in the history), nothing is selected; one reaching into the
    /// result stays and is selected. Also on an image turned and cropped.
    #[test]
    fn drawn_outside_goes() {
        use crate::edit::doc::Doc;
        use crate::edit::history::History;
        for kind in [Kind::Rect, Kind::Ellipse, Kind::Arrow, Kind::Line, Kind::Pen, Kind::Highlight, Kind::Cover, Kind::Lens, Kind::Bubble] {
            let mut w = Window::new("p/a.png".into(), Default::default(), Tool::Draw(kind));
            w.doc = Doc::new(64, 48, None);
            w.doc.angle = 90.0;
            w.doc.crop = crate::rotate::Crop { cx: 0.0, cy: 0.0, w: 40.0, h: 60.0 };
            // A stamp already there, selected.
            w.doc.objects.push(geom::stamp(Pt::new(0.0, 0.0), 90.0, w.style(Kind::Stamp)));
            w.selected = Some(0);
            let mut history = History::new(w.doc.clone());
            let draw = |w: &mut Window, from: Pt, to: Pt| {
                w.doc.objects.push(geom::drawn(kind, from, to, w.doc.angle, w.style(kind), false).unwrap());
                w.hold = Some(Hold::Draw { kind, from, index: Some(w.doc.objects.len() - 1) });
                draw_ended(w);
            };
            // Turned by 90°, image y from 30 to 32 is left of the result (x = -30 to -32 there).
            draw(&mut w, Pt::new(-10.0, 30.0), Pt::new(10.0, 31.0));
            history.push(w.doc.clone());
            assert!(w.doc.objects.len() == 1 && w.selected.is_none() && !w.focus_text && w.hold.is_none(), "{kind:?} outside");
            assert!(!history.can_undo(), "{kind:?}: no step");
            // From there to y = 10, in the result.
            draw(&mut w, Pt::new(-10.0, 30.0), Pt::new(10.0, 10.0));
            assert_eq!((w.doc.objects.len(), w.selected, w.focus_text), (2, Some(1), kind == Kind::Bubble), "{kind:?} reaching in");
        }
    }
}

#[cfg(test)]
mod keys {
    use eframe::egui;

    use crate::audit_family_1::{Harness, folder, own_folder};
    use crate::edit::geom::Kind;
    use crate::edit_page::Tool;

    /// A frame of the app with `events` and the modifiers held.
    fn frame(h: &mut Harness, events: Vec<egui::Event>, modifiers: egui::Modifiers) -> egui::FullOutput {
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 800.0));
        let events = std::iter::once(egui::Event::ModifiersChanged(modifiers)).chain(events).collect();
        let mut raw = egui::RawInput { screen_rect: Some(screen), events, max_texture_side: Some(16384), ..Default::default() };
        eframe::App::raw_input_hook(&mut h.app, &h.ctx, &mut raw);
        let (ctx, app) = (h.ctx.clone(), &mut h.app);
        let mut out = ctx.run_ui(raw, |ui| eframe::App::ui(app, ui, &mut eframe::Frame::_new_kittest()));
        out.textures_delta.clear();
        out
    }

    /// #344: Alt + click with the Spotlight, which has no colour, does nothing: no colour taken,
    /// nothing on the clipboard.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn alt_click_with_the_spotlight() {
        if own_folder("edit_page::canvas::keys::alt_click_with_the_spotlight") {
            return;
        }
        let mut h = Harness::new(&folder("keys-344", &["a.png"]));
        let a = h.app.files()[0].path.clone();
        h.app.open_editor(Some(a), Tool::Select);
        h.until(|a| a.editor.as_ref().is_some_and(crate::edit_page::Window::read), "the editor's picture read");
        h.app.editor.as_mut().unwrap().choose(Tool::Draw(Kind::Spotlight));
        for _ in 0..3 {
            h.frame(Vec::new());
        }
        let at = h.ctx.content_rect().center();
        let alt = egui::Modifiers::ALT;
        let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: alt };
        let mut copied = Vec::new();
        for events in [vec![egui::Event::PointerMoved(at)], vec![button(true)], vec![button(false)], vec![], vec![]] {
            let out = frame(&mut h, events, alt);
            copied.extend(out.platform_output.commands.into_iter().filter_map(|c| match c {
                egui::OutputCommand::CopyText(t) => Some(t),
                _ => None,
            }));
        }
        let w = h.app.editor.as_ref().unwrap();
        assert!(copied.is_empty() && w.note.is_none(), "Alt + click with the Spotlight took a colour: {copied:?} {:?}", w.note.as_ref().map(|n| &n.0));
    }

    /// CTRLAL: the editor on a picture of 800 × 600 with `tool`, for a mouse in a slow frame.
    fn slow_editor(name: &str, tool: Tool) -> Harness {
        let dir = folder(name, &[]);
        image::DynamicImage::new_rgb8(800, 600).save(dir.join("a.png")).unwrap();
        let mut h = Harness::new(&dir);
        let a = h.app.files()[0].path.clone();
        h.app.open_editor(Some(a), Tool::Select);
        h.until(|a| a.editor.as_ref().is_some_and(crate::edit_page::Window::read), "the editor's picture read");
        h.app.editor.as_mut().unwrap().choose(tool);
        (0..3).for_each(|_| h.frame(Vec::new()));
        h
    }

    /// The first frames of a gesture, then its last events: each in a frame (`true`), or all in one.
    /// What `seen` reads after it.
    fn gesture<T>(h: &mut Harness, before: &[egui::Event], last: &[egui::Event], apart: bool, seen: impl Fn(&crate::edit_page::Window) -> T) -> T {
        before.iter().for_each(|e| h.frame(vec![e.clone()]));
        match apart {
            true => last.iter().for_each(|e| h.frame(vec![e.clone()])),
            false => h.frame(last.to_vec()),
        }
        h.frame(vec![egui::Event::ModifiersChanged(egui::Modifiers::NONE)]);
        // Long enough for the wheel's zoom to end, and for the next click not to be a double one.
        (0..60).for_each(|_| h.frame(Vec::new()));
        seen(h.app.editor.as_ref().unwrap())
    }

    /// A drag from the middle, let go in its last events with `m` held; `after` is held when they end.
    fn drawn(h: &Harness, m: egui::Modifiers, after: egui::Modifiers) -> (Vec<egui::Event>, Vec<egui::Event>) {
        use egui::Event::{ModifiersChanged, PointerButton, PointerMoved};
        let at = h.ctx.content_rect().center();
        let button = |pos, pressed| PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: m };
        let to = at + egui::vec2(150.0, 60.0);
        (vec![PointerMoved(at), ModifiersChanged(m), button(at, true), PointerMoved(at + egui::vec2(40.0, 20.0))], vec![PointerMoved(to), button(to, false), ModifiersChanged(after)])
    }

    /// CTRLAL: a shape drawn, or a part chosen, with Shift is as wide as it is tall: by Shift as it is
    /// when the button is let go, not as it is when a slow frame ends.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn shift_squares_in_a_slow_frame() {
        if own_folder("edit_page::canvas::keys::shift_squares_in_a_slow_frame") {
            return;
        }
        let (none, shift) = (egui::Modifiers::NONE, egui::Modifiers::SHIFT);
        let square = |a: crate::edit::doc::Area| (a.w - a.h).abs() < 1.5;
        let mut wrong = Vec::new();
        for tool in [Tool::Draw(Kind::Rect), Tool::Marquee] {
            let mut h = slow_editor(if tool == Tool::Marquee { "slow-part" } else { "slow-square" }, tool);
            for (m, after, wanted) in [(shift, none, true), (none, shift, false)] {
                for apart in [true, false] {
                    let w = h.app.editor.as_mut().unwrap();
                    (w.selected, w.marquee) = (None, None);
                    w.doc.objects.clear();
                    w.choose(tool);
                    h.frame(Vec::new());
                    let (before, last) = drawn(&h, m, after);
                    let got = gesture(&mut h, &before, &last, apart, |w| match w.doc.objects.last().map(|o| &o.shape) {
                        Some(crate::edit::doc::Shape::Rect(a)) => Some(square(*a)),
                        _ => w.marquee.map(square),
                    });
                    if got != Some(wanted) {
                        wrong.push(format!("{tool:?}, held {m:?}, after it {after:?}, a frame for each event {apart}: square {got:?}, not {wanted}"));
                    }
                }
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    /// CTRLAL: Alt + click with a drawing tool takes a colour, a click alone does not.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn alt_click_in_a_slow_frame() {
        if own_folder("edit_page::canvas::keys::alt_click_in_a_slow_frame") {
            return;
        }
        let (none, alt) = (egui::Modifiers::NONE, egui::Modifiers::ALT);
        let mut h = slow_editor("slow-pick", Tool::Draw(Kind::Rect));
        let at = h.ctx.content_rect().center();
        let mut wrong = Vec::new();
        for (m, after, wanted) in [(alt, none, true), (none, alt, false)] {
            for apart in [true, false] {
                (0..60).for_each(|_| h.frame(Vec::new()));
                h.frame(vec![egui::Event::PointerMoved(at)]);
                let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: m };
                let last = [egui::Event::ModifiersChanged(m), button(true), button(false), egui::Event::ModifiersChanged(after)];
                // The code of the colour taken goes on the clipboard.
                let mut got = false;
                let mut frame = |events| {
                    h.frame(events);
                    got |= h.copied.is_some();
                };
                match apart {
                    true => last.iter().for_each(|e| frame(vec![e.clone()])),
                    false => frame(last.to_vec()),
                }
                frame(vec![egui::Event::ModifiersChanged(none)]);
                if got != wanted {
                    wrong.push(format!("held {m:?}, after it {after:?}, a frame for each event {apart}: colour taken {got}"));
                }
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    /// CTRLAL: in Rotate and crop Shift + wheel turns by 0.1° and the wheel alone zooms; elsewhere
    /// Ctrl + wheel zooms once, not twice.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn wheel_in_a_slow_frame() {
        if own_folder("edit_page::canvas::keys::wheel_in_a_slow_frame") {
            return;
        }
        let (none, shift, ctrl) = (egui::Modifiers::NONE, egui::Modifiers::SHIFT, egui::Modifiers::COMMAND);
        let mut wrong = Vec::new();
        for (tool, cases) in [(Tool::Crop, vec![(shift, none), (none, shift)]), (Tool::Select, vec![(ctrl, none), (none, ctrl)])] {
            let mut h = slow_editor(if tool == Tool::Crop { "slow-wheel-crop" } else { "slow-wheel" }, tool);
            let at = h.ctx.content_rect().center();
            for (m, after) in cases {
                // The angle, and how large the picture is.
                let mut start = (0.0, 0.0);
                let got = [true, false].map(|apart| {
                    let w = h.app.editor.as_mut().unwrap();
                    w.set_angle(0.0);
                    w.view = None;
                    h.frame(Vec::new());
                    start = (0.0, h.app.editor.as_ref().unwrap().shown.1);
                    let wheel = egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta: egui::vec2(0.0, 1.0), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers: m };
                    gesture(&mut h, &[egui::Event::PointerMoved(at)], &[egui::Event::ModifiersChanged(m), wheel, egui::Event::ModifiersChanged(after)], apart, |w| (w.doc.angle, w.shown.1))
                });
                let [quick, slow] = got;
                assert!(quick != start, "{tool:?} {m:?}: the wheel did nothing");
                if quick.0 != slow.0 || (quick.1 / slow.1 - 1.0).abs() > 0.03 {
                    wrong.push(format!("{tool:?}, held {m:?}, after it {after:?}: {slow:?} in a slow frame, else {quick:?}"));
                }
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    /// The middle of the canvas: the largest control dragged. The crop, not moved, is in it.
    fn middle(h: &Harness) -> egui::Pos2 {
        h.ctx.viewport(|v| v.prev_pass.widgets.layers().flat_map(|(_, w)| w.iter()).filter(|w| w.sense.senses_drag()).map(|w| w.rect).max_by(|a, b| a.area().total_cmp(&b.area()))).unwrap().center()
    }

    /// CTRLAL: the image turned by a corner of the crop, with Shift by 15°: by Shift as it is when the
    /// button is let go, and as far as the pointer went, also in a slow frame.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn crop_turned_in_a_slow_frame() {
        use egui::Event::{ModifiersChanged, PointerButton, PointerMoved};
        if own_folder("edit_page::canvas::keys::crop_turned_in_a_slow_frame") {
            return;
        }
        let (none, shift) = (egui::Modifiers::NONE, egui::Modifiers::SHIFT);
        let mut h = slow_editor("slow-crop-turn", Tool::Crop);
        let w = h.app.editor.as_ref().unwrap();
        let corner = middle(&h) + egui::vec2(w.doc.crop.w, w.doc.crop.h) / 2.0 * w.shown.1;
        // Out of the corner's own reach (`GRAB`), where a drag resizes.
        let (at, near, far) = (corner + egui::vec2(16.0, 16.0), corner + egui::vec2(-10.0, 30.0), corner + egui::vec2(-120.0, 80.0));
        let button = |pos, pressed, modifiers| PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers };
        let mut wrong = Vec::new();
        for (m, after) in [(shift, none), (none, shift)] {
            for let_go in [true, false] {
                let before = [PointerMoved(at), ModifiersChanged(m), button(at, true, m), PointerMoved(near)];
                let last = match let_go {
                    true => vec![PointerMoved(far), button(far, false, m), ModifiersChanged(after)],
                    false => vec![PointerMoved(far), ModifiersChanged(after)],
                };
                let turned = [true, false].map(|apart| {
                    h.app.editor.as_mut().unwrap().set_angle(0.0);
                    before.iter().for_each(|e| h.frame(vec![e.clone()]));
                    match apart {
                        true => last.iter().for_each(|e| h.frame(vec![e.clone()])),
                        false => h.frame(last.clone()),
                    }
                    if !let_go {
                        h.frame(vec![button(far, false, after)]);
                    }
                    h.frame(vec![ModifiersChanged(none)]);
                    (0..60).for_each(|_| h.frame(Vec::new()));
                    h.app.editor.as_ref().unwrap().doc.angle
                });
                // Held when the button is let go: with it the angle goes by 15°.
                let snaps = if let_go { m } else { after } == shift;
                assert!(turned[0] != 0.0 && (turned[0] % 15.0 == 0.0) == snaps, "held {m:?}, after it {after:?}, let go in the frame {let_go}: turned by {}", turned[0]);
                if turned[0] != turned[1] {
                    wrong.push(format!("held {m:?}, after it {after:?}, let go in the frame {let_go}: {turned:?}"));
                }
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    /// What a drag on the canvas does goes to where the button is let go, also when its last move and
    /// the button let go come in one frame (in Rotate and crop that move was lost), and no further when
    /// the pointer has gone on, or clicked there, before the frame ends.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn let_go_in_the_frame_of_the_last_move() {
        use crate::edit_page::{Window, patch::REACH};
        use egui::vec2;
        if own_folder("edit_page::canvas::keys::let_go_in_the_frame_of_the_last_move") {
            return;
        }
        let mut h = slow_editor("slow-last-move", Tool::Crop);
        let button = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        // Two pixels of the image a point: the crop, 400 × 300, is 200 × 150 on the screen, the
        // rectangle drawn on the photo 50 × 50, both in the middle.
        let (crop, select) = (Tool::Crop, Tool::Select);
        let cases = [
            ("the crop's corner", crop, false, vec2(100.0, 75.0), vec2(60.0, 40.0)),
            ("the image turned", crop, false, vec2(116.0, 91.0), vec2(20.0, 140.0)),
            ("the crop moved", crop, false, vec2(10.0, 10.0), vec2(50.0, 40.0)),
            ("the view moved in Rotate and crop", crop, false, vec2(-180.0, 0.0), vec2(-120.0, 30.0)),
            ("the line of Straighten", crop, true, vec2(-60.0, 0.0), vec2(60.0, 15.0)),
            ("an object moved", select, false, vec2(25.0, 10.0), vec2(65.0, 30.0)),
            ("an object's corner", select, true, vec2(25.0, 25.0), vec2(65.0, 45.0)),
            ("an object turned", select, true, vec2(0.0, -25.0 - REACH), vec2(60.0, -20.0)),
            ("the view moved with Select", select, false, vec2(-80.0, 50.0), vec2(-40.0, 20.0)),
            ("a rectangle", Tool::Draw(Kind::Rect), false, vec2(-80.0, 40.0), vec2(-40.0, 65.0)),
            ("a line by hand", Tool::Draw(Kind::Pen), false, vec2(-80.0, 40.0), vec2(-40.0, 65.0)),
            ("a part chosen", Tool::Marquee, false, vec2(-80.0, 40.0), vec2(-40.0, 65.0)),
        ];
        let mut wrong = Vec::new();
        for (what, tool, on, from, to) in cases {
            // Past egui's threshold, and not on the way straight to the end.
            let half_way = (from + to) / 2.0 + vec2(4.0, -10.0);
            let mut drag = |last: egui::Vec2, apart: bool, on_after: Option<egui::Vec2>, click: bool| {
                let w = h.app.editor.as_mut().unwrap();
                w.choose(tool);
                w.set_angle(0.0);
                (w.doc.crop, w.view, w.marquee) = (crate::rotate::Crop::centred(400.0, 300.0), Some((egui::Vec2::ZERO, 0.5)), None);
                w.doc.objects = vec![crate::edit::geom::drawn(Kind::Rect, crate::edit::doc::Pt::new(-50.0, -50.0), crate::edit::doc::Pt::new(50.0, 50.0), 0.0, w.style(Kind::Rect), false).unwrap()];
                // Straighten on, or the object selected.
                (w.straighten, w.selected) = (on && tool == Tool::Crop, (on && tool == Tool::Select).then_some(0));
                h.frame(Vec::new());
                let c = middle(&h);
                let before = [egui::Event::PointerMoved(c + from), button(c + from, true), egui::Event::PointerMoved(c + half_way)];
                let mut events = vec![egui::Event::PointerMoved(c + last), button(c + last, false)];
                events.extend(on_after.map(|p| egui::Event::PointerMoved(c + p)));
                if let Some(p) = on_after.filter(|_| click) {
                    events.extend([button(c + p, true), button(c + p, false)]);
                }
                gesture(&mut h, &before, &events, apart, |w: &Window| format!("{:?}", (w.doc.crop, w.doc.angle, w.view, w.marquee, &w.doc.objects)))
            };
            let (half, quick) = (drag(half_way, true, None, false), drag(to, true, None, false));
            assert!(half != quick, "{what}: the drag did nothing in its second half: {quick}");
            let past = Some(to + vec2(30.0, 20.0));
            for (how, got) in [("a frame for each event", drag(to, true, past, false)), ("let go in the frame of the last move", drag(to, false, None, false)), ("the pointer gone on after it", drag(to, false, past, false))] {
                if got != quick {
                    wrong.push(format!("{what}, {how}: {got}, not {quick}"));
                }
            }
            let (quick, slow) = (drag(to, true, past, true), drag(to, false, past, true));
            if slow != quick {
                wrong.push(format!("{what}, a click after it: {slow}, not {quick}"));
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    /// The eyedropper dragged takes the colour where it is let go, not the one of a click after it in the
    /// same slow frame.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn colour_taken_where_it_is_let_go() {
        use egui::vec2;
        if own_folder("edit_page::canvas::keys::colour_taken_where_it_is_let_go") {
            return;
        }
        let dir = folder("slow-pick-drag", &[]);
        // Red on the left, blue on the right.
        image::RgbImage::from_fn(800, 600, |x, _| image::Rgb(if x < 400 { [255, 0, 0] } else { [0, 0, 255] })).save(dir.join("a.png")).unwrap();
        let mut h = Harness::new(&dir);
        let a = h.app.files()[0].path.clone();
        h.app.open_editor(Some(a), Tool::Select);
        h.until(|a| a.editor.as_ref().is_some_and(crate::edit_page::Window::read), "the editor's picture read");
        (0..3).for_each(|_| h.frame(Vec::new()));
        h.app.editor.as_mut().unwrap().picking = Some(super::super::picked::Target::Line);
        let c = middle(&h);
        let (red, blue) = (c - vec2(60.0, 0.0), c + vec2(60.0, 0.0));
        let button = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        for e in [egui::Event::PointerMoved(blue), button(blue, true), egui::Event::PointerMoved(c + vec2(20.0, 0.0))] {
            h.frame(vec![e]);
        }
        h.frame(vec![egui::Event::PointerMoved(red), button(red, false), egui::Event::PointerMoved(blue), button(blue, true), button(blue, false)]);
        assert_eq!(h.app.editor.as_ref().unwrap().just_picked, Some([255, 0, 0]));
    }

    /// A line by hand goes through every place the pointer went, also when a slow frame brings many
    /// of its moves at once: it cut straight to the last one. No further than where it is let go.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn line_by_hand_in_a_slow_frame() {
        use crate::edit::doc::Shape;
        use egui::Event::PointerMoved;
        if own_folder("edit_page::canvas::keys::line_by_hand_in_a_slow_frame") {
            return;
        }
        let mut h = slow_editor("slow-pen", Tool::Draw(Kind::Pen));
        let c = middle(&h);
        // Half a circle.
        let at = |k: usize| c + 60.0 * egui::Vec2::angled(std::f32::consts::PI * k as f32 / 12.0);
        let button = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        let moves = |from: usize, to: usize| (from..=to).map(|k| PointerMoved(at(k))).collect::<Vec<_>>();
        let quick: Vec<Vec<egui::Event>> = moves(1, 12).into_iter().map(|e| vec![e]).chain([vec![button(at(12), false)]]).collect();
        let last = |from| [moves(from, 12), vec![button(at(12), false), PointerMoved(at(0))]].concat();
        let mut drawn = |frames: Vec<Vec<egui::Event>>| {
            h.app.editor.as_mut().unwrap().doc.objects.clear();
            h.frame(vec![PointerMoved(at(0))]);
            h.frame(vec![button(at(0), true)]);
            frames.into_iter().for_each(|events| h.frame(events));
            (0..60).for_each(|_| h.frame(Vec::new()));
            match h.app.editor.as_ref().unwrap().doc.objects.as_slice() {
                [o] => if let Shape::Pen(points) = &o.shape { points.clone() } else { panic!("not a line by hand: {o:?}") },
                other => panic!("not one line: {other:?}"),
            }
        };
        let quick = drawn(quick);
        assert!(quick.len() >= 12, "the line has {} points", quick.len());
        assert_eq!(drawn(vec![moves(1, 12), vec![button(at(12), false)]]), quick, "drawn in one frame");
        assert_eq!(drawn(vec![moves(1, 4), last(5)]), quick, "the last moves in the frame the button is let go");
    }
}
