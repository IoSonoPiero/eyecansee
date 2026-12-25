//! Save as…: the preview, one place for the two images: at the left of a line the original, at its
//! right the file that will be written, decoded back; fitted, or at 100% and moved by dragging. The
//! line is moved with the mouse, by its handle or anywhere on it, and with the keyboard; a screen
//! reader is told it as a slider from 0 to 100.

use eframe::egui;
use egui::accesskit::{Action, ActionData};
use egui::{Color32, Key, Rect, pos2, vec2};

use super::panel::{at, column};
use super::{Window, measures};
use crate::App;
use crate::mipmap::Picture;
use crate::paint::{paint_turned, turned_size, zoomed_place};
use crate::transform::Turn;

/// Half the width of the line that takes the mouse.
const GRAB: f32 = 5.0;
/// An error over the foot of the preview is never wider than this.
const ERROR_MOST: f32 = 560.0;
/// Around an error, inside the preview.
const ERROR_EDGE: f32 = 16.0;

impl App {
    /// The preview in `rect`: of the original `tex` and of the new file.
    pub(super) fn split_view(&self, ui: &mut egui::Ui, w: &mut Window, tex: &Picture, rect: Rect) {
        // Not a stop of Tab: the keyboard does nothing on it.
        let r = at(ui, rect, "view", |ui| ui.allocate_exact_size(rect.size(), egui::Sense::DRAG).1);
        let ppp = ui.ctx().pixels_per_point();
        if w.actual && let Some(d) = crate::input_hook::drag_moved(ui, &r) {
            w.pan -= d * ppp;
        }
        let painter = ui.painter_at(rect);
        // The neutral ground of the editor, with the edge and the corners of the cards beside it.
        let (edge, round) = (ui.visuals().widgets.noninteractive.bg_stroke, ui.visuals().window_corner_radius);
        painter.rect_filled(rect, round, crate::theme::stage(ui.visuals()));
        // Where the image goes and which part of it, the same for both: a new file of another size
        // (an icon) is drawn as large as the original.
        let (size, turn) = (turned_size(tex, w.options.turn), w.options.turn);
        let (dest, uv) = if w.actual {
            zoomed_place(ppp, rect, size, 1.0, &mut w.pan)
        } else {
            let scale = (rect.width() / size.x).min(rect.height() / size.y).min(1.0 / ppp);
            (Rect::from_center_size(rect.center(), size * scale), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)))
        };
        let seen = dest.intersect(rect);
        let result = match &w.result {
            Some(Ok((_, Some(tex)))) => Some(tex.clone()),
            _ => None,
        };
        if let Some(result) = &result {
            let x = measures::line_x(w.split, seen.x_range(), ppp);
            let side = |from: f32, to: f32| painter.with_clip_rect(Rect::from_x_y_ranges(from..=to, rect.y_range()).intersect(rect));
            // Turned and flipped as in the viewer, as the new file already is.
            paint_turned(&side(rect.left(), x), tex, dest, uv, turn);
            paint_turned(&side(x, rect.right()), result, dest, uv, Turn::default());
        } else {
            paint_turned(&painter, tex, dest, uv, turn);
        }
        painter.rect_stroke(rect, round, edge, egui::StrokeKind::Inside);
        self.names_over(&painter, w, result.is_some(), seen, rect);
        if result.is_some() {
            self.split_line(ui, w, &painter, seen, rect);
        }
        self.failed_over(ui, w, rect);
    }

    /// The names of the two images over the preview; of the new one also that it is being made, or
    /// that its format has no preview (`shown`: there is one).
    fn names_over(&self, painter: &egui::Painter, w: &Window, shown: bool, seen: Rect, view: Rect) {
        let t = |id| self.i18n.t(id);
        let (original, converted) = (t("convert-original"), t("convert-result"));
        let working = w.busy || w.grabbing;
        let second = match &w.result {
            _ if shown && working => Some(format!("{converted} · {}", t("convert-working"))),
            _ if shown => Some(converted.clone()),
            _ if working => Some(t("convert-working")),
            Some(Ok((_, None))) => Some(t("convert-no-preview")),
            _ => None,
        };
        // As the names alone need it: the first stays where it is as the second gets longer.
        let room = measures::tag_room(seen, view, [&original, &converted].map(|s| tag(painter, s, f32::INFINITY).1));
        let first = tag(painter, &original, f32::INFINITY);
        let second = second.map(|s| tag(painter, &s, measures::tag_most(room)));
        let corners = measures::tags(room, first.1, second.as_ref().map_or(egui::Vec2::ZERO, |s| s.1));
        for (corner, (galley, size)) in corners.into_iter().zip(std::iter::once(first).chain(second)) {
            // White on a dark ground, read on any picture.
            painter.rect_filled(Rect::from_min_size(corner, size), 4.0, Color32::from_black_alpha(165));
            painter.galley(corner + TAG_PAD, galley, Color32::WHITE);
        }
    }

    /// The line between the two images and its handle.
    fn split_line(&self, ui: &mut egui::Ui, w: &mut Window, painter: &egui::Painter, seen: Rect, view: Rect) {
        let ppp = ui.ctx().pixels_per_point();
        let place = |split: f32| pos2(measures::line_x(split, seen.x_range(), ppp), measures::handle_y(seen.y_range(), view.y_range()));
        let handle = place(w.split);
        let foot = seen.bottom().max(handle.y);
        let line = Rect::from_x_y_ranges(handle.x - GRAB..=handle.x + GRAB, seen.top()..=foot);
        let grab = Rect::from_center_size(handle, egui::Vec2::splat(2.0 * measures::HANDLE)).union(line);
        let name = self.i18n.t("convert-split");
        let r = ui.interact(grab, ui.scope_id().with("split-line"), egui::Sense::click_and_drag()).on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
        if let Some(to) = r.interact_pointer_pos().filter(|_| r.dragged_by(egui::PointerButton::Primary)) {
            w.split = measures::dragged(to.x, seen.x_range());
        }
        if r.double_clicked() {
            w.split = 0.5;
        }
        self.split_keys(ui, w, &r);
        let r = r.on_hover_text(&name);
        r.widget_info(|| egui::WidgetInfo::slider(true, f64::from(w.split * 100.0).round(), &name));
        ui.ctx().accesskit_node_builder(r.id, |node| {
            node.set_min_numeric_value(0.0);
            node.set_max_numeric_value(100.0);
            node.set_numeric_value_step(2.0);
            node.add_action(Action::SetValue);
            node.add_action(Action::Increment);
            node.add_action(Action::Decrement);
        });
        paint_line(ui, painter, place(w.split), seen.top()..=foot, r.has_focus());
    }

    /// The keys on the line `r`, or what a screen reader asks of it.
    fn split_keys(&self, ui: &egui::Ui, w: &mut Window, r: &egui::Response) {
        let (steps, asked) = ui.input(|i| {
            let count = |a| i.num_accesskit_action_requests(r.id, a) as i32;
            let value = i.accesskit_action_requests(r.id, Action::SetValue).filter_map(|q| if let Some(ActionData::NumericValue(v)) = q.data { Some(v) } else { None }).last();
            (count(Action::Increment) - count(Action::Decrement), value)
        });
        if let Some(v) = asked.filter(|v| v.is_finite()) {
            w.split = (v as f32 / 100.0).clamp(0.0, 1.0);
        }
        w.split = measures::moved(w.split, measures::Keys { steps, ..Default::default() });
        if !r.has_focus() {
            return;
        }
        // All four stay here: ↑ and ↓ would take the keyboard to another control.
        let arrows = egui::EventFilter { horizontal_arrows: true, vertical_arrows: true, ..Default::default() };
        ui.memory_mut(|m| m.set_focus_lock_filter(r.id, arrows));
        let keys = ui.input(|i| measures::Keys {
            steps: i.num_presses(Key::ArrowRight) as i32 - i.num_presses(Key::ArrowLeft) as i32,
            shift: i.events.iter().any(|e| matches!(e, egui::Event::Key { pressed: true, modifiers, .. } if modifiers.shift)),
            home: i.key_pressed(Key::Home),
            end: i.key_pressed(Key::End),
        });
        w.split = measures::moved(w.split, keys);
    }

    /// Why the new file could not be made, or written: over the foot of the preview, where it has
    /// room and moves nothing; longer than the preview, it scrolls.
    fn failed_over(&self, ui: &mut egui::Ui, w: &Window, view: Rect) {
        let Some(e) = self.result_error(w).or_else(|| w.error.clone()) else { return };
        let frame = crate::theme::card(ui.visuals()).fill(ui.visuals().window_fill).shadow(ui.visuals().popup_shadow);
        let around = frame.total_margin().sum();
        let wide = (view.width() - 2.0 * ERROR_EDGE).min(ERROR_MOST);
        let inner = wide - around.x;
        let tall = (crate::error_bar::inline_height(ui, &e, inner).ceil() + around.y).min(view.height() - 2.0 * ERROR_EDGE);
        let place = Rect::from_min_size(pos2(view.center().x - wide / 2.0, view.bottom() - ERROR_EDGE - tall), vec2(wide, tall));
        at(ui, place, "failed", |ui| {
            frame.show(ui, |ui| {
                let room = Rect::from_min_size(ui.cursor().min, vec2(inner, tall - around.y));
                ui.set_min_size(room.size());
                column(ui, room, "failed-text", |ui| _ = crate::error_bar::inline(ui, &e));
            });
        });
    }
}

/// Between a name over the preview and the edge of its dark ground.
const TAG_PAD: egui::Vec2 = vec2(8.0, 4.0);

/// The words of a name over the preview, at most `most` wide with its ground, and how large that is.
fn tag(painter: &egui::Painter, text: &str, most: f32) -> (std::sync::Arc<egui::Galley>, egui::Vec2) {
    let font = egui::FontId::new(13.0, egui::FontFamily::Name(crate::BOLD.into()));
    let galley = painter.layout(text.to_string(), font, Color32::WHITE, most - 2.0 * TAG_PAD.x);
    let size = galley.size() + 2.0 * TAG_PAD;
    (galley, size)
}

/// The line, white with a dark edge, along `along`, and its handle around `handle`, with the ring of
/// the other controls when it has the keyboard.
fn paint_line(ui: &egui::Ui, painter: &egui::Painter, handle: egui::Pos2, along: std::ops::RangeInclusive<f32>, focus: bool) {
    painter.vline(handle.x, along.clone(), egui::Stroke::new(4.0, Color32::from_black_alpha(70)));
    painter.vline(handle.x, along, egui::Stroke::new(2.0, Color32::WHITE));
    let ring = if focus { egui::Stroke::new(3.0, crate::theme::solid(ui.visuals())) } else { egui::Stroke::new(1.0, Color32::from_black_alpha(110)) };
    painter.circle(handle, measures::HANDLE, Color32::WHITE, ring);
    for side in [-1.0, 1.0] {
        let (tip, back) = (handle + vec2(side * 10.0, 0.0), handle + vec2(side * 4.0, 0.0));
        painter.add(egui::Shape::convex_polygon(vec![tip, back + vec2(0.0, -5.5), back + vec2(0.0, 5.5)], Color32::from_gray(70), egui::Stroke::NONE));
    }
}

#[cfg(test)]
mod tests;
